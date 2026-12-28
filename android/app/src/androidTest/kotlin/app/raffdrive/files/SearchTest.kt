package app.raffdrive.files

import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.api.models.FoundInside
import app.raffdrive.api.models.Inside
import app.raffdrive.net.Api
import app.raffdrive.store.Line
import app.raffdrive.store.Store
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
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
        runBlocking { withTimeout(9000) { search.find(text).first(isGood) } }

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

    @Test fun whatIsReadLaterStandsAtTheEnd() {
        raff.put("a", "One")
        raff.put("b", "Two")
        fun inside(id: String) = raff.items.getValue(id).run {
            FoundInside(
                bytes, changedAt, changedBy, fileKind, hasLarge, hasLink, hasSmall, id, isFolder, isStarred, name,
                scan, sharedWith, tags, version, drive, folder, level, link, openedAt, sharedBy, listOf("", "word", "")
            )
        }
        var isRead = false
        raff.inside = {
            if (isRead) Inside(listOf(inside("b"), inside("a")), 0) else Inside(listOf(inside("a")), 1)
        }
        assertEquals(1, find("word") { it.hasInside }.also { isRead = true }.unread)
        isRead = false
        val last = find("word") { hits -> (hits.inside.size == 2).also { isRead = hits.hasInside } }
        assertEquals(listOf("One", "Two"), names(last.inside.map { it.first }))
    }
}
