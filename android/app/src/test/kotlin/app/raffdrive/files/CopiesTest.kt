package app.raffdrive.files

import app.raffdrive.api.models.Level
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.store.Entry
import app.raffdrive.view.linesOf
import java.io.IOException
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okhttp3.OkHttpClient
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class CopiesTest {
    @get:Rule val home = TemporaryFolder()
    private val bytes = ByteArray(300_000) { (it * 7).toByte() }
    private val asked = ArrayList<String>()
    private var isWeak = false
    private var status = 206
    private val server = MockWebServer()

    @Before fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val range = request.headers["Range"]
                asked += range ?: "all"
                if (status > 299) return MockResponse(code = status)
                val rest = bytes.drop(range?.filter(Char::isDigit)?.toInt() ?: 0).toByteArray()
                val answer = MockResponse.Builder().code(if (range == null) 200 else 206).body(Buffer().write(rest))
                if (isWeak) answer.onResponseBody(SocketEffect.CloseSocket())
                isWeak = false
                return answer.build()
            }
        }
        server.start()
    }

    @After fun stop() = server.close()

    private fun copies(most: Long = 10_000_000) =
        Copies(home.root.resolve("copies"), home.root.resolve("kept"), { Api(server.url("/"), OkHttpClient()) }, most)

    private fun entry(version: String, name: String = "Boat.pdf") = Entry(
        "id", name, name, false, "top", "d", Level.view, bytes.size.toLong(), 0, null, version, null, null,
        hasSmall = false, hasLarge = false, hasLink = false, isStarred = false, sharedWith = 0
    )

    @Test fun aBrokenConnectionGoesOnWhereItWas() = runBlocking {
        isWeak = true
        val heard = ArrayList<Long>()
        assertArrayEquals(bytes, copies().get(entry("1")) { heard += it }.readBytes())
        assertEquals("all", asked.first())
        assertEquals(2, asked.size)
        assertEquals(heard.sorted(), heard)
        assertEquals(bytes.size.toLong(), heard.last())
    }

    @Test fun nothingComesTwice() = runBlocking {
        val copies = copies()
        val both = listOf(async { copies.get(entry("1")) }, async { copies.get(entry("1")) }).map { it.await() }
        assertEquals(both[0], both[1])
        // It has another name now, and an app that opens it shows that one.
        assertEquals("Ship.pdf", copies.get(entry("1", "Ship.pdf")).name)
        assertEquals(1, asked.size)
    }

    @Test fun whatNobodyOpenedForLongestGoesFirst() = runBlocking {
        val copies = copies(most = 700_000)
        copies.get(entry("1"))
        copies.get(entry("2"))
        home.root.resolve("copies/id 1").setLastModified(2)
        home.root.resolve("copies/id 2").setLastModified(1)
        copies.get(entry("3"))
        assertNotNull(copies.have(entry("1")))
        assertNull(copies.have(entry("2")))
        assertNotNull(copies.have(entry("3")))
    }

    @Test fun whatStaysIsNeverTidiedAway() = runBlocking {
        val copies = copies(most = 1)
        copies.get(entry("1"))
        assertEquals(home.root.resolve("kept/id 1/Boat.pdf"), copies.keep(entry("1")))
        copies.keep(entry("2"))
        copies.get(entry("3"))
        // The first one only moved.
        assertEquals(3, asked.size)
        assertNotNull(copies.have(entry("1")))
        val other = entry("9").copy(id = "other")
        copies.keep(other)
        copies.keepOnly(listOf(entry("2")))
        assertNull(copies.have(entry("1")))
        assertNull(copies.have(other))
        assertNotNull(copies.have(entry("2")))
    }

    @Test fun theOldVersionStaysUntilTheNewOneIsHere() = runBlocking {
        val copies = copies()
        copies.keep(entry("1"))
        copies.keepOnly(listOf(entry("2")))
        status = 503
        assertArrayEquals(bytes, copies.getOrOlder(entry("2")).readBytes())
        assertThrows(IOException::class.java) { runBlocking { copies.get(entry("2")) } }
        status = 206
        copies.keep(entry("2"))
        copies.keepOnly(listOf(entry("2")))
        assertNull(copies.have(entry("1")))
        assertNotNull(copies.have(entry("2")))
    }

    @Test fun aBrokenCopyIsNone() = runBlocking {
        val copies = copies()
        copies.keep(entry("1")).writeBytes(ByteArray(5))
        assertNull(copies.have(entry("1")))
        assertArrayEquals(bytes, copies.keep(entry("1")).readBytes())
    }

    @Test fun aNoIsAskedOnce() {
        status = 403
        assertThrows(Refused::class.java) { runBlocking { copies().get(entry("1")) } }
        assertEquals(1, asked.size)
    }

    @Test fun textsFromWindowsAndEndlessLines() {
        assertEquals(listOf("a", "", "é"), linesOf("\uFEFFa\n\r\né".toByteArray()))
        assertEquals(listOf("a", "b"), linesOf(byteArrayOf(-1, -2, 97, 0, 10, 0, 98, 0)))
        assertEquals(3, linesOf("x".repeat(5000).toByteArray()).size)
        assertEquals(listOf(""), linesOf(ByteArray(0)))
    }
}
