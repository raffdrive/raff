package app.raffdrive.net

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ApiTest {
    private val server = MockWebServer().apply { start() }

    @After fun stop() = server.close()

    private fun refused(answer: MockResponse): Refused {
        server.enqueue(answer)
        val api = Api(server.url("/"), OkHttpClient())
        return assertThrows(Refused::class.java) { runBlocking { api.start() } }
    }

    /** A proxy says these while Raff starts again. Whoever believes it throws away files that are there. */
    @Test fun onlyRaffKnowsWhatIsThere() {
        for (code in listOf(401, 403, 404)) {
            val said = refused(MockResponse(code = code, body = """{"message":"No."}"""))
            assertEquals(code to "No.", said.status to said.message)
            assertTrue(said.isFinal)
            val proxy = refused(MockResponse(code = code, body = "404 page not found"))
            assertEquals(502, proxy.status)
            assertFalse(proxy.isFinal)
        }
        // This one is meant, also when a proxy says it: the file is too big for it.
        assertTrue(refused(MockResponse(code = 413)).isFinal)
        assertFalse(Refused(408, null).isFinal)
    }

    /** What waits to be sent has to wait for the newer app too, and not be thrown away. */
    @Test fun anAppThatIsTooOldKnowsIt() {
        val fit = MutableStateFlow(Fit.Fine)
        val api = Api(server.url("/"), httpClient("test", fit) { "de" })
        server.enqueue(MockResponse(code = 426, body = """{"message":"Too old."}"""))
        assertFalse(assertThrows(Refused::class.java) { runBlocking { api.logOut() } }.isFinal)
        assertEquals(Fit.AppTooOld, fit.value)
        assertEquals("de", server.takeRequest().headers["Accept-Language"])
        server.enqueue(MockResponse(body = "{}"))
        runBlocking { api.logOut() }
        assertEquals(Fit.Fine, fit.value)
    }
}
