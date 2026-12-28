package app.raffdrive.login

import app.raffdrive.net.API
import app.raffdrive.net.Refused
import app.raffdrive.net.ServerTooOld
import java.io.IOException
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private const val START =
    """{"api":$API,"isSetUp":true,"me":null,"sso":[],"onlySso":false,"scansFiles":true,"somethingNew":{"a":1}}"""

class DoorsTest {
    private val server = MockWebServer()
    private val http = OkHttpClient()

    @Before fun start() = server.start()

    @After fun stop() = server.close()

    private fun find(typed: String) = runBlocking { findDoor(http, typed) }

    @Test fun `without https only at home, and it says so`() {
        // The first knock is https and fails, the second one is http.
        server.enqueue(MockResponse(body = START))
        server.enqueue(MockResponse(body = START))
        val door = find(" localhost:${server.port} ")
        assertTrue(door.isOpenToAll)
        assertEquals("http://localhost:${server.port}/", door.address.toString())
        assertTrue(door.start.scansFiles)
    }

    @Test fun `the address of any page is enough`() {
        server.enqueue(MockResponse(body = START))
        val door = find("http://localhost:${server.port}/folder/123?a=b#c")
        assertEquals("http://localhost:${server.port}/", door.address.toString())
        assertEquals("/api/start", server.takeRequest().url.encodedPath)
    }

    @Test fun `a server that sends us on is found where it really is`() {
        MockWebServer().use { other ->
            other.start()
            other.enqueue(MockResponse(body = START))
            val there = other.url("/api/start").toString()
            server.enqueue(MockResponse.Builder().code(301).setHeader("Location", there).build())
            assertEquals(other.port, find("http://localhost:${server.port}").address.port)
        }
    }

    @Test fun `something else is no Raff, and a broken one is not called that`() {
        val address = "http://localhost:${server.port}"
        server.enqueue(MockResponse(body = "<html>Welcome to nginx</html>"))
        assertThrows(NoRaff::class.java) { find(address) }
        server.enqueue(MockResponse(code = 404))
        assertThrows(NoRaff::class.java) { find(address) }
        server.enqueue(MockResponse(code = 502))
        assertThrows(Refused::class.java) { find(address) }
        assertThrows(NoRaff::class.java) { find("http://") }
        // Not at home, so http is not even tried.
        assertThrows(IOException::class.java) { find("raff.invalid") }
    }

    @Test fun `it says who of both is too old`() {
        val address = "http://localhost:${server.port}"
        server.enqueue(MockResponse(body = START.replace("\"api\":$API", "\"api\":0")))
        assertThrows(ServerTooOld::class.java) { find(address) }
        server.enqueue(MockResponse(code = 426, body = """{"message":"This app is too old."}"""))
        assertEquals(426, assertThrows(Refused::class.java) { find(address) }.status)
        assertEquals(
            "$API",
            server.run {
                takeRequest()
                takeRequest()
            }.headers["raff-app"]
        )
    }

    @Test fun `what is at home`() {
        val here = listOf("192.168.1.5", "10.0.0.2", "172.20.1.1", "100.100.1.1", "127.0.0.1", "nas", "nas.local") +
            listOf("::1", "fd12:3456::1", "fe80::1")
        for (host in here) assertTrue(host, isAtHome(host))
        val outside = listOf("files.example.com", "8.8.8.8", "172.32.0.1", "100.128.0.1", "192.169.1.1", "2001:db8::1")
        for (host in outside) assertFalse(host, isAtHome(host))
    }
}
