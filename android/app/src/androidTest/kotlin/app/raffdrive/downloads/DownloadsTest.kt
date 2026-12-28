package app.raffdrive.downloads

import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.files.Copies
import app.raffdrive.files.FakeRaff
import app.raffdrive.files.Files
import app.raffdrive.going.Going
import app.raffdrive.net.Api
import app.raffdrive.store.Entry
import app.raffdrive.store.Step
import app.raffdrive.store.Store
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout

class DownloadsTest {
    @get:Rule val most: Timeout = Timeout.seconds(60)
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val raff = FakeRaff()
    private val server = MockWebServer().apply { dispatcher = raff }
    private var life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val here = File(context.filesDir, "test")
    private val outside = Outside(context)
    private val name = "Raff test ${System.nanoTime() % 1_000_000}"
    private lateinit var store: Store
    private lateinit var files: Files
    private lateinit var copies: Copies
    private lateinit var downloads: Downloads
    private lateinit var kept: Kept

    @Before fun start() {
        server.start()
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        begin()
    }

    /** As if the app was closed and opened again. */
    private fun begin() {
        life.cancel()
        life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val api = Api(server.url("/"), OkHttpClient())
        files = Files(store, life, { api }, {})
        copies = Copies(here.resolve("opened"), here.resolve("kept"), { api })
        downloads = Downloads(store, files, copies, outside, life, { api }, { "${it.message}" }, {}, {}, {})
        kept = Kept(store, files, copies, downloads, { true }, {})
        life.launch {
            downloads.wakeUp()
            kept.follow()
        }
    }

    @After fun stop() {
        runBlocking { life.coroutineContext.job.cancelAndJoin() } // before what it uses is closed
        store.close()
        server.close()
        here.deleteRecursively()
        saved().keys.forEach(::forget)
    }

    private suspend fun until(isGood: (Going) -> Boolean) = withTimeoutOrNull(20_000) { downloads.now.first(isGood) }
        ?: error("${downloads.now.value}, ${downloads.list()}")

    private suspend fun stays(isGood: (Stays) -> Boolean) = withTimeout(20_000) { kept.now.first(isGood) }

    private suspend fun entry(id: String): Entry = files.these(listOf(id)).single()

    /** What this test put into the folder "Download" of the phone, whole or not. */
    private fun saved(): Map<String, ByteArray> {
        if (Build.VERSION.SDK_INT < 29) return old().associate { it.relativeTo(home).path to it.readBytes() }
        val place = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val columns = arrayOf("_id", "relative_path", "_display_name")
        val all = LinkedHashMap<String, ByteArray>()
        context.contentResolver.query(place, columns, "owner_package_name = ?", arrayOf(context.packageName), null)!!
            .use {
                while (it.moveToNext()) {
                    val path = it.getString(1).removePrefix("Download/") + it.getString(2)
                    if (!path.startsWith(name)) continue
                    val uri = place.buildUpon().appendPath(it.getString(0)).build()
                    all[path] = context.contentResolver.openInputStream(uri)!!.use { file -> file.readBytes() }
                }
            }
        return all
    }

    @Suppress("DEPRECATION")
    private val home = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)

    private fun old() = home.listFiles().orEmpty().filter { it.name.startsWith(name) }
        .flatMap { it.walk() }.filter { it.isFile }

    private fun forget(path: String) {
        home.resolve(path).delete()
        if (Build.VERSION.SDK_INT < 29) return
        val place = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        context.contentResolver.delete(place, "_display_name = ?", arrayOf(path.substringAfterLast('/')))
    }

    @Test fun aFolderComesWithItsFolders() = runBlocking {
        raff.put("trip", name, isFolder = true)
        raff.put("day", "Day 1", "trip", isFolder = true)
        raff.put("a", "$name a.txt", "trip", bytes = 200_000)
        raff.put("b", "$name b.txt", "day", bytes = 0)
        raff.put("c", "$name c.strange", "day", bytes = 5)
        files.askNow()
        files.open("top")
        downloads.save(listOf(entry("trip")))
        val now = until(Going::isOver)
        assertEquals(3, now.done)
        assertEquals(now.bytes, now.arrived)
        val saved = saved()
        assertEquals(
            setOf("$name/$name a.txt", "$name/Day 1/$name b.txt", "$name/Day 1/$name c.strange"),
            saved.keys
        )
        assertArrayEquals(raff.contentOf("a"), saved["$name/$name a.txt"])
    }

    @Test fun saysWhenThereIsNothingToSave() = runBlocking {
        raff.put("empty", name, isFolder = true)
        raff.put("too", "Also empty", "empty", isFolder = true)
        files.open("top")
        assertFalse(downloads.save(listOf(entry("empty"))))
        raff.put("a", "$name a.txt", "too")
        files.askNow()
        assertTrue(downloads.save(listOf(entry("empty"))))
    }

    @Test fun itGoesOnWhereItStopped() = runBlocking {
        raff.put("a", "$name.bin", bytes = 3_000_000)
        files.open("top")
        raff.breaksAfter = 500_000
        downloads.save(listOf(entry("a")))
        until { it.arrived > 700_000 }
        begin()
        until(Going::isOver)
        assertArrayEquals(raff.contentOf("a"), saved()["$name.bin"])
        assertTrue("${raff.asked}", raff.asked.last { it.startsWith("a from") } != "a from 0")
    }

    @Test fun aNoStopsNoOther() = runBlocking {
        for (n in 1..9) raff.put("$n", "$name $n.txt", bytes = 10)
        files.open("top")
        raff.refused += "5"
        downloads.save((1..9).map { entry("$it") })
        val now = until(Going::isOver)
        assertEquals(8 to 1, now.done to now.failed)
        assertEquals("Not yours.", downloads.list().single { it.step == Step.Failed }.why)
        raff.refused.clear()
        downloads.tryAgain()
        assertEquals(9, until { it.isOver && it.failed == 0 }.done)
        assertEquals(9, saved().size)
    }

    /** Android itself only counts to 32. */
    @Test fun theSameNameAgainAndAgain() {
        val places = List(40) { outside.begin("", "$name.txt", 0) }
        try {
            places.forEach(outside::finish)
            assertTrue(places.all { outside.lengthOf(it) != null })
        } finally {
            places.forEach { if (Build.VERSION.SDK_INT >= 29) outside.forget(it) else File(it).delete() }
        }
    }

    @Test fun whoeverStopsItHasNothingHalf() = runBlocking {
        raff.put("a", "$name.bin", bytes = 3_000_000)
        files.open("top")
        raff.breaksAfter = 100_000
        downloads.save(listOf(entry("a")))
        until { it.arrived > 100_000 }
        downloads.clear()
        assertEquals(emptySet<String>(), saved().keys)
        assertFalse(downloads.now.value.isShown)
    }

    @Test fun whatStaysIsAlwaysAsOnTheServer() = runBlocking {
        raff.put("trip", "Trip", isFolder = true)
        raff.put("day", "Day 1", "trip", isFolder = true)
        raff.put("a", "a.txt", "trip", bytes = 1000, version = "a1")
        raff.put("b", "b.txt", "day", bytes = 2000, version = "b1")
        files.askNow()
        files.open("top")
        kept.keep(listOf(entry("trip")))
        val stays = stays { it.files == 2 && it.missing == 0 }
        assertEquals(3000L, stays.bytes)
        assertEquals(setOf("trip", "day", "a", "b"), stays.here)
        assertEquals(2, until(Going::isOver).done)
        downloads.clear()

        // One is new, one changed, and one went away. Nobody has to press anything.
        raff.put("c", "c.txt", "day", bytes = 3000, version = "c1")
        raff.put("a", "a2.txt", "trip", bytes = 1500, version = "a2")
        raff.remove("b")
        files.askNow()
        stays { it.bytes == 4500L && it.missing == 0 }
        assertEquals(setOf("a a2", "c c1"), here.resolve("kept").list()!!.toSet())
        assertFalse(downloads.now.value.isShown)

        // Without a network, and after the app was closed.
        raff.isLost = true
        begin()
        stays { it.files == 2 }
        assertArrayEquals(raff.contentOf("a"), copies.get(entry("a")).readBytes())

        kept.leave(listOf(entry("trip")))
        assertEquals(Stays(), kept.now.value)
        assertEquals(emptySet<String>(), here.resolve("kept").list()!!.toSet())
    }

    @Test fun whatNobodyWaitsForEndsWhereItWas() = runBlocking {
        raff.put("a", "a.bin", bytes = 1000, version = "a1")
        raff.put("b", "b.bin", bytes = 3_000_000, version = "b1")
        files.open("top")
        kept.keep(listOf(entry("a")))
        stays { it.files == 1 }
        raff.breaksAfter = 100_000
        kept.keep(listOf(entry("b")))
        until { it.arrived > 100_000 }
        kept.stop()
        assertEquals(listOf("a"), kept.now.value.chosen)
        assertEquals(setOf("a a1"), here.resolve("kept").list()!!.toSet())
    }
}
