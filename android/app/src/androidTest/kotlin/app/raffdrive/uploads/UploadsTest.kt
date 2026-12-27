package app.raffdrive.uploads

import android.net.Uri
import android.util.Base64
import androidx.core.net.toFile
import androidx.core.net.toUri
import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.api.models.Compared
import app.raffdrive.api.models.IfExists
import app.raffdrive.api.models.NewFile
import app.raffdrive.api.models.OnDevice
import app.raffdrive.api.models.Outcome
import app.raffdrive.api.models.Progress
import app.raffdrive.net.Api
import app.raffdrive.net.json
import app.raffdrive.store.Batch
import app.raffdrive.store.Store
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.zip.CRC32
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okhttp3.MultipartReader
import okhttp3.OkHttpClient
import okio.Buffer
import okio.ByteString
import okio.ByteString.Companion.toByteString
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Only what is needed to say whether it is the same file: films are too big for the memory of a phone. */
private data class Saved(val path: String, val bytes: Long, val sum: Long)

private fun sumOf(bytes: ByteString) = CRC32().apply { update(bytes.asByteBuffer()) }

/** Saves what arrives, and breaks when it is told to. */
private class FakeUploads : Dispatcher() {
    val saved = CopyOnWriteArrayList<Saved>()
    val asked = CopyOnWriteArrayList<String>()
    private class Begun(val path: String, val all: Long, var here: Long = 0, val sum: CRC32 = CRC32())

    private val begun = HashMap<String, Begun>()
    var problem: (path: String) -> MockResponse? = { null }

    @Synchronized override fun dispatch(request: RecordedRequest): MockResponse {
        val path = request.url.encodedPath.removePrefix("/api/")
        asked += "${request.method} $path"
        problem(path)?.let { return it }
        return when {
            path.endsWith("/compare") -> compare(json.decodeFromString(request.body!!.utf8()))

            path.endsWith("/files") -> bundle(request)

            path.endsWith("/uploads") -> begin(request)

            request.method == "PATCH" -> piece(path.substringAfter('/'), request)

            else -> begun[path.substringAfter('/')]?.let { say(Progress(it.here, it.all, null)) }
                ?: MockResponse(code = 404)
        }
    }

    private fun compare(some: List<OnDevice>): MockResponse {
        fun which(isRight: (OnDevice, Long) -> Boolean) = some.indices.filter { at ->
            saved.any { it.path == some[at].path && isRight(some[at], it.bytes) }
        }.map(Int::toLong)
        return say(Compared(which { it, bytes -> it.bytes == bytes }, which { it, bytes -> it.bytes != bytes }))
    }

    private fun bundle(request: RecordedRequest): MockResponse {
        val kind = request.headers["Content-Type"]!!.substringAfter("boundary=")
        val parts = MultipartReader(Buffer().write(request.body!!), kind)
        val list: List<NewFile> = json.decodeFromString(parts.nextPart()!!.body.readUtf8())
        return say(
            list.map {
                val bytes = parts.nextPart()!!.body.readByteString()
                saved += Saved(it.path, bytes.size.toLong(), sumOf(bytes).value)
                Outcome(null, it.path, null)
            }
        )
    }

    private fun begin(request: RecordedRequest): MockResponse {
        val about = request.headers["Upload-Metadata"]!!.split(",").associate {
            it.substringBefore(' ') to String(Base64.decode(it.substringAfter(' '), Base64.DEFAULT))
        }
        val id = "u${begun.size}"
        begun[id] = Begun(about["path"]!!, request.headers["Upload-Length"]!!.toLong())
        return MockResponse.Builder().code(201).addHeader("Location", "/api/uploads/$id").build()
    }

    private fun piece(id: String, request: RecordedRequest): MockResponse {
        val it = begun[id]!!
        val body = request.body!!
        if (request.headers["Upload-Offset"]!!.toLong() != it.here) return MockResponse(code = 409)
        it.sum.update(body.asByteBuffer())
        it.here += body.size
        if (it.here == it.all) saved += Saved(it.path, it.all, it.sum.value)
        return MockResponse.Builder().code(204).addHeader("Upload-Offset", "${it.here}").build()
    }

    private inline fun <reified T> say(it: T) = MockResponse(body = json.encodeToString(it))
}

class UploadsTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val raff = FakeUploads()
    private val server = MockWebServer().apply { dispatcher = raff }
    private var life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val here = File(context.cacheDir, "test").apply { mkdirs() }
    private var loggedOut = 0
    private lateinit var store: Store
    private lateinit var uploads: Uploads

    private val outbox = File(context.filesDir, "outbox")

    @Before fun start() {
        outbox.deleteRecursively()
        server.start()
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        uploads = begin()
    }

    /** As if the app was closed and opened again. */
    private fun begin(): Uploads {
        life.cancel()
        life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val api = Api(server.url("/"), OkHttpClient())
        return Uploads(Batch.Mine, store, Source(context), life, { api }, { "$it" }, {}, { loggedOut += 1 }, {})
            .also { runBlocking { it.wakeUp() } }
    }

    @After fun stop() {
        life.cancel()
        store.close()
        server.close()
        here.deleteRecursively()
    }

    private fun file(name: String, bytes: Int, value: Int = 1): Uri =
        File(here, name).apply {
            parentFile!!.mkdirs()
        }.also { it.writeBytes(ByteArray(bytes) { value.toByte() }) }.toUri()

    private suspend fun until(isGood: (Going) -> Boolean) = withTimeout(20_000) { uploads.now.first(isGood) }

    private fun saved() = raff.saved.map { it.path }.sorted()

    private fun there(path: String, bytes: Long) = Saved(path, bytes, 0)

    @Test fun smallOnesGoTogether() = runBlocking {
        val some = List(120) { file("photo $it.jpg", 1000 + it, it) } + file("empty.txt", 0)
        uploads.add("top", some)
        val now = until(Going::isOver)
        assertEquals(121, now.done)
        assertEquals(now.bytes, now.arrived)
        val sums = some.map { sumOf(it.toFile().readBytes().toByteString()).value }
        assertEquals(sums.sorted(), raff.saved.map(Saved::sum).sorted())
        val asked = raff.asked.size
        assertTrue("$asked questions", asked < 60)
    }

    @Test fun whatIsThereDoesNotGoAgain() = runBlocking {
        raff.saved += there("same.txt", 10)
        raff.saved += there("other.txt", 10)
        uploads.add("top", listOf(file("same.txt", 10), file("other.txt", 11), file("new.txt", 12)))
        val now = until { it.taken == 1 && it.done == 1 }
        assertEquals(1, now.same)
        assertEquals(listOf("other.txt"), now.takenNames)
        uploads.answer(IfExists.keepBoth)
        assertEquals(2, until(Going::isOver).done)

        uploads.add("top", listOf(file("other.txt", 13)))
        until { it.taken == 1 }
        uploads.answer(IfExists.skip)
        assertEquals(1, until(Going::isOver).skipped)
    }

    @Test fun twoWithTheSameNameBothGo() = runBlocking {
        uploads.add("top", listOf(file("a/boat.jpg", 10), file("b/boat.jpg", 20)))
        assertEquals(2, until(Going::isOver).done)
        assertEquals(listOf(10L, 20L), raff.saved.map(Saved::bytes).sorted())
    }

    @Test fun aBigOneGoesOnWhereItStopped() = runBlocking {
        val part = ByteString.of(*ByteArray(1024 * 1024) { it.toByte() })
        var pieces = 0
        raff.problem = { path -> if (path == "uploads/u0" && ++pieces == 2) MockResponse(code = 503) else null }
        val big = file("film.mp4", 0)
        big.toFile().outputStream().use { film -> repeat(70) { part.write(film) } }
        val sum = CRC32().apply { repeat(70) { update(part.asByteBuffer()) } }.value
        uploads.add("top", listOf(big))
        until { it.arrived >= 64L * 1024 * 1024 }
        big.toFile().delete() // our copy goes on

        uploads = begin()
        assertEquals(1, until(Going::isOver).done)
        assertEquals(Saved("film.mp4", 70L * 1024 * 1024, sum), raff.saved.single())
        assertEquals(1, raff.asked.count { it == "POST folders/top/uploads" })
    }

    @Test fun aLostConnectionStopsNothing() = runBlocking {
        raff.problem = { MockResponse.Builder().onRequestStart(SocketEffect.ShutdownConnection).build() }
        uploads.add("top", listOf(file("a.txt", 10)))
        until { it.isWaiting }
        raff.problem = { null }
        uploads.lookAgain()
        assertEquals(1, until(Going::isOver).done)
    }

    @Test fun oneThatIsGoneDoesNotStopTheOthers() = runBlocking {
        uploads.pause()
        uploads.add("top", List(5) { file("$it.txt", 10) })
        File(store.waiting().needed()[2].toUri().path!!).delete()
        uploads.goOn()
        val now = until(Going::isOver)
        assertEquals(4 to 1, now.done to now.failed)
        assertEquals("2.txt", uploads.failed().single().path)
    }

    @Test fun aRefusedOneSaysWhy() = runBlocking {
        raff.problem = { if (it.endsWith("/files")) MockResponse(code = 507) else null }
        uploads.add("top", listOf(file("a.txt", 10)))
        assertEquals(1, until(Going::isOver).failed)
        raff.problem = { null }
        uploads.tryAgain()
        assertEquals(1, until { it.done == 1 }.all)
    }

    @Test fun loggedOutStopsEverything() = runBlocking {
        raff.problem = { MockResponse(code = 401) }
        uploads.add("top", listOf(file("a.txt", 10)))
        withTimeout(5000) { while (loggedOut == 0) kotlinx.coroutines.delay(20) }
        assertEquals(1, loggedOut)
    }

    @Test fun nothingStaysOnThePhone() = runBlocking {
        uploads.pause()
        uploads.add("top", listOf(file("a.txt", 10)))
        assertEquals(1, outbox.list()!!.size)
        uploads.cancel()
        assertEquals(0, outbox.list()!!.size)
        assertEquals(false, uploads.now.value.isShown)
        assertEquals(emptyList<String>(), saved())
    }
}
