package app.raffdrive.photos

import android.content.ContentValues
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore.Images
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
import java.io.File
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
    private lateinit var store: Store
    private lateinit var uploads: Uploads
    private lateinit var photos: AutoUpload

    /** Does the phone let it go now? */
    private var hasWifi = true
    private val month = DateTimeFormatter.ofPattern("yyyy/MM").format(LocalDate.now())

    private fun clean() = context.contentResolver
        .delete(Images.Media.EXTERNAL_CONTENT_URI, "${MediaColumns.DISPLAY_NAME} like 'raff-test%'", null)

    @Before fun start() {
        clean()
        server.start()
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        val api = Api(server.url("/"), OkHttpClient())
        uploads = Uploads(Batch.Photos, store, Source(context), life, { api }, { "$it" }, {}, {}, {
            if (hasWifi) life.launch { uploads.finish() }
        })
        photos = AutoUpload(context, store, life, uploads) { Account("", "", "", "", "", "top") }
    }

    @After fun stop() {
        runBlocking { life.coroutineContext.job.cancelAndJoin() } // before what it uses is closed
        LookWork.end(context)
        store.close()
        server.close()
        clean()
    }

    private fun take(name: String, folder: String = "DCIM/Camera", bytes: Int = 100) {
        val about = ContentValues().apply {
            put(MediaColumns.DISPLAY_NAME, name)
            put(MediaColumns.MIME_TYPE, "image/jpeg")
            if (Build.VERSION.SDK_INT >= 29) {
                put(MediaColumns.RELATIVE_PATH, folder)
                put(MediaColumns.IS_PENDING, 1)
            } else {
                @Suppress("DEPRECATION")
                val file = File(Environment.getExternalStorageDirectory(), "$folder/$name").apply {
                    parentFile!!.mkdirs()
                }
                put(@Suppress("DEPRECATION") MediaColumns.DATA, file.path)
            }
        }
        val uri = context.contentResolver.insert(Images.Media.EXTERNAL_CONTENT_URI, about)!!
        context.contentResolver.openOutputStream(uri)!!.use { it.write(ByteArray(bytes)) }
        val isReady = ContentValues().apply {
            if (Build.VERSION.SDK_INT >= 29) put(MediaColumns.IS_PENDING, 0) else put(MediaColumns.SIZE, bytes)
        }
        context.contentResolver.update(uri, isReady, null, null)
        taken += uri
    }

    private fun saved() = raff.saved.map { it.path }.filter { "raff-test" in it }.sorted()

    private suspend fun untilDone() = withTimeout(20_000) { photos.state.first { it.waiting == 0 && !it.now.isShown } }

    @Test fun newOnesGoOnce() = runBlocking {
        take("raff-test-1.jpg")
        take("raff-test-2.jpg", "Pictures/Other")
        photos.look()
        assertEquals("off until somebody turns it on", emptyList<String>(), saved())

        photos.change { it.copy(isOn = true) }
        untilDone()
        val first = "Camera uploads/$month/raff-test-1.jpg"
        assertEquals(listOf(first), saved())

        take("raff-test-3.jpg")
        photos.look()
        photos.look()
        untilDone()
        assertEquals(listOf(first, "Camera uploads/$month/raff-test-3.jpg"), saved())

        // Off and on again, or moved away on the server: still not a second time.
        raff.saved.clear()
        photos.change { it.copy(isOn = false) }
        photos.change { it.copy(isOn = true) }
        untilDone()
        assertEquals(emptyList<String>(), saved())
    }

    @Test fun anotherDateAloneIsNoOtherPhoto() = runBlocking {
        take("raff-test-1.jpg")
        photos.change { it.copy(isOn = true) }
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
        photos.change { it.copy(isOn = true, albums = setOf(other.id)) }
        untilDone()
        assertEquals(listOf("Camera uploads/$month/raff-test-2.jpg"), saved())
    }

    @Test fun withoutWifiTheyWait() = runBlocking {
        hasWifi = false
        take("raff-test-1.jpg")
        take("raff-test-2.jpg")
        photos.change { it.copy(isOn = true) }
        photos.state.first { it.waiting >= 2 }
        assertEquals(emptyList<String>(), saved())

        // One is deleted while it waits. Nobody misses it.
        context.contentResolver.delete(taken.removeAt(0), null, null)
        hasWifi = true
        uploads.beginAgain()
        assertEquals(0, untilDone().now.failed)
        assertEquals(listOf("Camera uploads/$month/raff-test-2.jpg"), saved())
    }

    @Test fun thoseThatDidNotWorkGoAgain() = runBlocking {
        raff.problem = { if (it.endsWith("/files")) MockResponse(code = 507) else null }
        take("raff-test-1.jpg")
        photos.change { it.copy(isOn = true) }
        withTimeout(10_000) { photos.state.first { it.now.failed > 0 } }
        raff.problem = { null }
        photos.look()
        untilDone()
        assertEquals(listOf("Camera uploads/$month/raff-test-1.jpg"), saved())
    }
}
