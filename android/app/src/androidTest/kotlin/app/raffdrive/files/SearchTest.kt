package app.raffdrive.files

import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.api.models.FoundInside
import app.raffdrive.api.models.Inside
import app.raffdrive.net.Api
import app.raffdrive.store.Line
import app.raffdrive.store.Store
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.consumeAsFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout

class SearchTest {
    @get:Rule val most: Timeout = Timeout.seconds(60)
    private val raff = FakeRaff()
    private val server = MockWebServer().apply { dispatcher = raff }
    private lateinit var store: Store
    private lateinit var search: Search

    @Before fun start() {
        server.start()
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        store = Room.inMemoryDatabaseBuilder<Store>(context).setDriver(AndroidSQLiteDriver()).build()
        search = Search(store.entries(), { Api(server.url("/"), OkHttpClient()) }) { found ->
            store.entries().save(found.map(::entry))
        }
    }

    @After fun stop() {
        store.close()
        server.close()
    }

    private fun find(text: String, isGood: (Hits) -> Boolean) =
        runBlocking { withTimeout(9000) { search.find(Wanted(text)).first(isGood) } }

    private fun inside(id: String) = raff.items.getValue(id).run {
        FoundInside(
            bytes, changedAt, changedBy, fileKind, hasLarge, hasLink, hasSmall, id, isFolder, isStarred, name,
            scan, sharedWith, tags, version, drive, folder, level, link, openedAt, sharedBy, 3, listOf("", "word", "")
        )
    }

    private fun names(lines: List<Line>) = lines.map { it.item.name }

    @Test fun whatThisPhoneKnowsIsThereFirst() = runBlocking {
        raff.put("a", "Boat 1")
        find("Boat") { it.hasNames }
        raff.put("b", "A Boat")
        assertEquals(listOf("Boat 1"), names(find("Boat") { true }.names))
        assertEquals(listOf("Boat 1", "A Boat"), names(find("Boat") { it.hasNames }.names))

        raff.isLost = true
        val hits = find("boat") { it.hasNames && it.hasInside }
        assertEquals(2, hits.names.size)
        assertNotNull(hits.trouble)
        assertTrue(hits.insideTrouble)
    }

    @Test fun whatDidNotAnswerIsAskedAgain() = runBlocking {
        repeat(100) { raff.put("$it", "Boat $it") }
        val boats = Wanted("Boat")
        raff.isLost = true
        val lost = find("Boat") { it.isWhole }
        assertNotNull(lost.trouble)
        search.remember(boats, lost)
        raff.isLost = false
        val again = Channel<Hits>(Channel.UNLIMITED)
        val job = launch { search.find(boats).collect(again::send) }
        val all = mutableListOf<Hits>()
        withTimeout(9000) { again.consumeAsFlow().first { all.add(it) && it.isWhole } }
        job.cancel()
        assertFalse("until then it is on its way", all.first().hasNames || all.first().hasInside)
        assertEquals(100, all.last().names.size)
        assertTrue(all.last().trouble == null && !all.last().insideTrouble)

        // The same lines came again, but the end of the list has to know that they came.
        search.remember(boats, all.last())
        assertEquals(0, search.find(boats).first().pages)
        assertEquals(1, find("Boat") { it.pages > 0 }.pages)
    }

    @Test fun shortWordsAreOnlyAtTheBeginning() {
        raff.put("a", "Boat")
        raff.put("b", "About")
        raff.put("c", "100% sure")
        find("") { it.hasNames }
        raff.isLost = true
        assertEquals(listOf("Boat"), names(find("bo") { true }.names))
        assertEquals(listOf("About"), names(find("bou") { true }.names))
        assertEquals(listOf("100% sure"), names(find("00%") { true }.names))
        assertEquals(emptyList<String>(), names(find("a%t") { true }.names))
    }

    @Test fun inAFolderOnlyWhatIsBelowIt() = runBlocking {
        raff.put("boats", "Boats", isFolder = true)
        raff.put("old", "Old", "boats", isFolder = true)
        raff.put("a", "Boat 1", "old")
        raff.put("b", "Boat 2")
        find("") { it.hasNames }
        raff.isLost = true
        val inBoats = search.find(Wanted("Boat", mapOf("in" to "boats"))).first()
        assertEquals("this phone knows it too", listOf("Boat 1"), names(inBoats.names))
        val pictures = search.find(Wanted("Boat", mapOf("type" to "picture"))).first()
        assertEquals("only the server knows kinds", emptyList<String>(), names(pictures.names))
    }

    @Test fun longListsComeInPages() = runBlocking {
        repeat(150) { raff.put("$it", "Boat $it") }
        val pages = MutableStateFlow(1)
        val all = Channel<Hits>(Channel.UNLIMITED)
        val job = launch { search.find(Wanted("Boat"), pages).collect(all::send) }
        val first = withTimeout(9000) { all.consumeAsFlow().first { it.hasNames }.also { pages.value = 2 } }
        assertEquals(100, first.names.size)
        assertTrue(first.hasMore)
        job.cancel()
        val whole =
            withTimeout(9000) { search.find(Wanted("Boat"), pages).first { it.names.size == 150 && !it.hasMore } }
        assertEquals("nothing is there twice", 150, whole.names.map { it.item.id }.distinct().size)
        assertTrue(raff.searched.any { "skip=100" in it })
    }

    @Test fun whatIsReadLaterStandsAtTheEnd() {
        raff.put("a", "One")
        raff.put("b", "Two")
        var isRead = false
        raff.inside = {
            if (isRead) Inside(listOf(inside("b"), inside("a")), true, 0) else Inside(listOf(inside("a")), false, 1)
        }
        assertEquals(1, find("word") { it.hasInside }.also { isRead = true }.unread)
        isRead = false
        val last = find("word") { hits -> (hits.inside.size == 2).also { isRead = hits.hasInside } }
        assertEquals(listOf("One", "Two"), names(last.inside.map { it.line }))
        assertTrue(last.hasMoreInside)
    }

    @Test fun whatIsAboutTheSameComesFromTheServer() {
        raff.put("a", "Lease")
        raff.put("b", "Mietvertrag")
        raff.similar = { Inside(listOf(inside("b")), false, 0) }
        val hits = find("rental contract") { it.isWhole }
        assertEquals(listOf("Mietvertrag"), names(hits.similar.map { it.line }))
        assertTrue("these words and no others", find("\"rental contract\"") { it.isWhole }.isEmpty)
        raff.searched.clear()
        val like = Wanted(filters = mapOf("like" to "a"))
        val same = runBlocking { withTimeout(9000) { search.find(like).first { it.isWhole } } }
        assertEquals(listOf("Mietvertrag"), names(same.similar.map { it.line }))
        assertTrue("the names say nothing about that", raff.searched.isEmpty())
    }
}
