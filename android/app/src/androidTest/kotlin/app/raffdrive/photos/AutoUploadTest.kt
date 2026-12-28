package app.raffdrive.photos

import android.content.ContentValues
import android.net.Uri
import android.os.Build
import android.provider.MediaStore.MediaColumns
import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.login.Account
import app.raffdrive.net.Api
import app.raffdrive.store.Batch
import app.raffdrive.store.Store
import app.raffdrive.uploads.FakeUploads
import app.raffdrive.uploads.Source
import app.raffdrive.uploads.Uploads
import java.time.Duration
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout

class AutoUploadTest {
    @get:Rule val most: Timeout = Timeout.seconds(60)
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val raff = FakeUploads()
    private val server = MockWebServer().apply { dispatcher = raff }
    private val life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val taken = ArrayList<Uri>()
    private val folder = PhotoFolder("f1", "Photos")
    private lateinit var store: Store
    private lateinit var uploads: Uploads
    private lateinit var photos: AutoUpload

    /** Does the phone let it go now? */
    private var hasWifi = true

    /** How far the clock of the phone went on. */
    private var later = Duration.ZERO
    private val month = DateTimeFormatter.ofPattern("yyyy/MM").format(LocalDate.now())

    @Before fun start() {
        removePhotos(context)
        server.start()
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        val api = Api(server.url("/"), OkHttpClient())
        uploads = Uploads(Batch.Photos, store, Source(context), life, { api }, { "$it" }, {}, {}, {
            if (hasWifi) life.launch { uploads.finish() }
        }, onNoFolder = { photos.lostFolder(it) })
        photos = AutoUpload(context, store, life, uploads, { System.currentTimeMillis() + later.toMillis() }) {
            Account("", "", "", "", "", "top")
        }
    }

    @After fun stop() {
        runBlocking { life.coroutineContext.job.cancelAndJoin() } // before what it uses is closed
        LookWork.end(context)
        store.close()
        server.close()
        removePhotos(context)
    }

    private fun take(name: String, folder: String = "DCIM/Camera", bytes: Int = 100) {
        taken += takePhoto(context, name, folder, ByteArray(bytes))
    }

    private fun saved() = raff.saved.map { it.path }.filter { "raff-test" in it }.sorted()

    private suspend fun untilDone() = withTimeout(20_000) { photos.state.first { it.waiting == 0 && !it.now.isShown } }

    @Test fun newOnesGoOnce() = runBlocking {
        take("raff-test-1.jpg")
        take("raff-test-2.jpg", "Pictures/Other")
        photos.look()
        assertEquals("off until somebody turns it on", emptyList<String>(), saved())

        photos.change { it.copy(isOn = true, folder = folder) }
        untilDone()
        val first = "$month/raff-test-1.jpg"
        assertEquals(listOf(first), saved())

        take("raff-test-3.jpg")
        photos.look()
        photos.look()
        untilDone()
        assertEquals(listOf(first, "$month/raff-test-3.jpg"), saved())

        // Off and on again, or moved away on the server: still not a second time.
        raff.saved.clear()
        photos.change { it.copy(isOn = false) }
        photos.change { it.copy(isOn = true, folder = folder) }
        untilDone()
        assertEquals(emptyList<String>(), saved())
    }

    @Test fun anotherDateAloneIsNoOtherPhoto() = runBlocking {
        take("raff-test-1.jpg")
        photos.change { it.copy(isOn = true, folder = folder) }
        untilDone()
        val first = saved()
        delay(1100)
        write(taken[0], 100)
        photos.look()
        untilDone()
        assertEquals(first, saved())

        // Somebody changed what is in it.
        delay(1100)
        write(taken[0], 150)
        photos.look()
        untilDone()
        assertEquals(first + first, saved())
    }

    private fun write(uri: Uri, bytes: Int) {
        context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(ByteArray(bytes)) }
        if (Build.VERSION.SDK_INT >= 29) return
        // There, the phone only looks at it again when somebody says so.
        val about = ContentValues().apply {
            put(MediaColumns.SIZE, bytes)
            put(MediaColumns.DATE_MODIFIED, System.currentTimeMillis() / 1000)
        }
        context.contentResolver.update(uri, about, null, null)
    }

    @Test fun onlyTheChosenAlbums() = runBlocking {
        take("raff-test-1.jpg")
        take("raff-test-2.jpg", "Pictures/Other")
        val other = photos.albums().single { it.name == "Other" }
        photos.change { it.copy(isOn = true, folder = folder, albums = setOf(other.id)) }
        untilDone()
        assertEquals(listOf("$month/raff-test-2.jpg"), saved())
    }

    @Test fun saysHowMuchItWillBe() = runBlocking {
        take("raff-test-1.jpg", "Pictures/Other", 300)
        take("raff-test-2.jpg", "Pictures/Other", 500)
        suspend fun other() = photos.albums().single { it.name == "Other" }
        assertEquals(listOf(2L, 800L, 2L, 800L), other().run { listOf(count.toLong(), bytes, new.toLong(), newBytes) })
        val id = other().id
        photos.change { it.copy(isOn = true, folder = folder, albums = setOf(id)) }
        untilDone()
        photos.change { it.copy(isOn = false) }
        assertEquals("they do not go again", listOf(2, 0), other().run { listOf(count, new) })
    }

    @Test fun saysWhenThePhoneHeldThemBack() = runBlocking {
        take("raff-test-1.jpg")
        later = Duration.ofDays(3)
        photos.change { it.copy(isOn = true, folder = folder) }
        untilDone()
        assertNull("what was there before did not wait for us", photos.held.first())

        later = Duration.ZERO
        photos.change { it.copy(isOn = false) }
        photos.change { it.copy(isOn = true, folder = folder) }
        take("raff-test-2.jpg")
        later = Duration.ofMinutes(2)
        photos.look()
        assertNull("a few minutes are normal", photos.held.first())

        later = Duration.ZERO
        photos.change { it.copy(isOn = false) }
        photos.change { it.copy(isOn = true, folder = folder) }
        take("raff-test-3.jpg")
        take("raff-test-4.jpg")
        later = Duration.ofHours(5)
        photos.look()
        val held = photos.held.first()!!
        assertEquals(2 to false, held.count to held.isTold)
        photos.toldHeld()
        photos.look()
        assertEquals("said once", held.copy(isTold = true), photos.held.first())
        photos.forgetHeld()
        assertNull(photos.held.first())
        untilDone()
        assertEquals(4, saved().size)
    }

    @Test fun withoutWifiTheyWait() = runBlocking {
        hasWifi = false
        take("raff-test-1.jpg")
        take("raff-test-2.jpg")
        photos.change { it.copy(isOn = true, folder = folder) }
        photos.state.first { it.waiting >= 2 }
        assertEquals(emptyList<String>(), saved())

        // One is deleted while it waits. Nobody misses it.
        context.contentResolver.delete(taken.removeAt(0), null, null)
        hasWifi = true
        uploads.beginAgain()
        assertEquals(0, untilDone().now.failed)
        assertEquals(listOf("$month/raff-test-2.jpg"), saved())
    }

    @Test fun thoseThatDidNotWorkGoAgain() = runBlocking {
        raff.problem = { if (it.endsWith("/files")) MockResponse(code = 507) else null }
        take("raff-test-1.jpg")
        photos.change { it.copy(isOn = true, folder = folder) }
        withTimeout(10_000) { photos.state.first { it.now.failed > 0 } }
        raff.problem = { null }
        photos.look()
        untilDone()
        assertEquals(listOf("$month/raff-test-1.jpg"), saved())
    }

    @Test fun withoutAFolderTheyWait() = runBlocking {
        take("raff-test-1.jpg")
        raff.problem = { path ->
            if ("f1" in path) MockResponse(code = 404, body = """{"message":"Not there."}""") else null
        }
        photos.change { it.copy(isOn = true, folder = folder) }
        withTimeout(10_000) { photos.choice.first { it?.folder == null } }
        assertEquals(true, photos.needsFolder)
        photos.look()
        assertEquals(emptyList<String>(), saved())

        // In another one all of them arrive.
        photos.change { it.copy(folder = PhotoFolder("f2", "Others")) }
        withTimeout(10_000) { while (saved().isEmpty()) delay(50) }
        assertEquals(listOf("$month/raff-test-1.jpg"), saved())
        assertEquals(true, "POST folders/f2/files" in raff.asked)
    }
}
