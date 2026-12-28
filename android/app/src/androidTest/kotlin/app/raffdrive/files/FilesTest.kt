package app.raffdrive.files

import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Level
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.store.Entry
import app.raffdrive.store.Store
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout

class FilesTest {
    @get:Rule val most: Timeout = Timeout.seconds(60)
    private val raff = FakeRaff()
    private val server = MockWebServer().apply { dispatcher = raff }
    private val life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var store: Store
    private lateinit var files: Files

    @Before fun start() {
        server.start()
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        files = begin()
    }

    /** As if the app was closed and opened again: only what is in the store is left. */
    private fun begin() = Files(store, life, { Api(server.url("/"), OkHttpClient()) }, {})

    @After fun stop() {
        runBlocking { life.coroutineContext.job.cancelAndJoin() } // before what it uses is closed
        store.close()
        server.close()
    }

    private fun names(folder: String = "top", isGood: (Listing?) -> Boolean = { true }) = runBlocking {
        withTimeout(5000) { files.folder(folder).first(isGood) }?.lines?.map { it.item.name }
    }

    @Test fun theBellKnowsHowMuchIsNew() = runBlocking {
        raff.unseen = 3
        files.askNow()
        assertEquals(3, files.unseen.value)
        files.sawNews()
        assertEquals(0, files.unseen.value)
    }

    @Test fun knowsWhereAFileIs() = runBlocking {
        raff.drives = listOf(Drive("top", "d", true, Level.owner, null, "", 0))
        raff.put("trips", "Trips", isFolder = true)
        raff.put("rome", "Rome", "trips", isFolder = true)
        raff.put("ticket", "Ticket.pdf", "rome")
        // Found by a search: this phone never saw the folders above it.
        raff.recent = listOf("ticket")
        files.load(Lists.Recent)
        val ticket = files.these(listOf("ticket")).single()
        suspend fun place(item: Entry) = files.placeOf(item, "My files", "Shared with me")
        assertEquals(listOf("My files", "Trips", "Rome"), place(ticket))
        // Somebody else shared it, and only it.
        assertEquals(listOf("Shared with me"), place(ticket.copy(folder = null)))
        // Or a folder above it.
        raff.items["trips"] = raff.items.getValue("trips").copy(folder = null)
        assertEquals(listOf("Shared with me", "Trips", "Rome"), place(ticket))
        raff.isLost = true
        assertFalse("Shared with me" in place(ticket.copy(folder = "never seen")))
    }

    @Test fun aFolderIsThereWithoutAskingAgain() = runBlocking {
        assertNull(names())
        raff.put("b", "File 10")
        raff.put("a", "file 9")
        raff.put("c", "Émile")
        raff.put("d", "zebra", isFolder = true)
        files.open("top")
        val inOrder = listOf("zebra", "Émile", "file 9", "File 10")
        assertEquals(inOrder, names())

        raff.isLost = true
        files = begin()
        raff.asked.clear()
        files.open("top")
        assertEquals(inOrder, names())
        assertEquals(emptyList<String>(), raff.asked)
    }

    @Test fun onlyWhatChangedIsAsked() = runBlocking {
        raff.put("sub", "Folder", isFolder = true)
        raff.put("in", "Inside", folder = "sub")
        for (n in 1..3) raff.put("$n", "File $n")
        files.askNow()
        files.open("top")
        files.open("sub")
        raff.asked.clear()

        raff.remove("1")
        raff.put("2", "Other name")
        raff.put("3", "File 3", folder = "sub")
        files.askNow()
        assertEquals(listOf("Folder", "Other name"), names { it?.lines?.size == 2 })
        assertEquals(listOf("File 3", "Inside"), names("sub"))
        assertEquals(emptyList<String>(), raff.asked.filter { it.startsWith("folders") })

        // With a folder goes everything that was in it.
        raff.remove("sub")
        files.askNow()
        assertEquals(listOf("Other name"), names { it?.lines?.size == 1 })
        assertNull(names("sub") { it == null })
    }

    @Test fun whatChangesWhileALongFolderComesIsNotLost() = runBlocking {
        for (n in 1..450) raff.put("$n", "File $n")
        files.askNow()
        raff.between = {
            raff.remove("1")
            raff.put("2", "New name")
            runBlocking { files.askNow() }
            raff.put("451", "File 451")
        }
        files.open("top")
        files.askNow()
        val all = names { it?.isWhole == true && it.lines.size == 450 }!!
        assertEquals("New name", all.last())
        assertFalse("File 1" in all)
        assertTrue("File 451" in all)
    }

    @Test fun whoLosesAFolderSeesNothingOfIt() = runBlocking {
        raff.put("sub", "Folder", isFolder = true)
        raff.put("in", "Inside", folder = "sub")
        files.askNow()
        files.open("top")
        files.open("sub")
        raff.isStarting = true
        assertThrows(Refused::class.java) { runBlocking { files.load("sub") } }
        raff.isStarting = false
        assertEquals("a proxy knows nothing about it", true, files.isKnown("sub"))

        raff.items -= "sub"
        raff.isOther = true
        files.askNow()
        val refused = assertThrows(Refused::class.java) { runBlocking { files.open("sub") } }
        assertEquals(404, refused.status)
        assertNull(names("sub") { it == null })
        assertEquals(emptyList<String>(), names { it?.lines?.isEmpty() == true })
    }

    @Test fun aListKeepsTheOrderOfTheServer() = runBlocking {
        for (n in 1..3) raff.put("$n", "File $n")
        raff.recent = listOf("3", "1")
        files.load(Lists.Recent)
        val recent = suspend { files.list(Lists.Recent).first { it != null }!!.lines.map { it.item.name } }
        assertEquals(listOf("File 3", "File 1"), recent())
        raff.recent = emptyList()
        files.load(Lists.Recent)
        assertEquals(emptyList<String>(), recent())
    }

    @Test fun withoutAnAnswerWhatIsKnownStays() = runBlocking {
        raff.put("1", "File 1")
        files.open("top")
        raff.isLost = true
        assertThrows(IOException::class.java) { runBlocking { files.load("top") } }
        assertEquals(listOf("File 1"), names())
    }

    @Test fun whatSomebodyDoesShowsAtOnce() = runBlocking {
        for (n in 1..3) raff.put("$n", "File $n")
        files.askNow()
        files.open("top")
        val all = files.folder("top").first { it != null }!!.lines.map { it.item }
        val api = Api(server.url("/"), OkHttpClient())
        var seen: List<String>? = null
        raff.before = { seen = names { it?.lines?.size == 1 } }
        raff.refused += "2"
        val changed = files.change(all.take(2), { null }) { api.delete<Unit>("items/${it.id}") }
        assertEquals("before the server said anything", listOf("File 3"), seen)
        assertEquals(listOf("1"), changed.done.map { it.id })
        assertEquals(403, (changed.trouble as Refused).status)
        assertEquals("what it refused is back", listOf("File 2", "File 3"), names { it?.lines?.size == 2 })

        // Without a network everything stays as it was.
        raff.isLost = true
        assertTrue(files.change(all.drop(1), { null }) { api.delete<Unit>("items/${it.id}") }.done.isEmpty())
        assertEquals(listOf("File 2", "File 3"), names { it?.lines?.size == 2 })
    }
}
