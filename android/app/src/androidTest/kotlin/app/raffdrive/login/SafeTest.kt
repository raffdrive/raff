package app.raffdrive.login

import java.security.KeyStore
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SafeTest {
    private fun lose() = KeyStore.getInstance("AndroidKeyStore").run {
        load(null)
        deleteEntry("test")
    }

    @After fun clean() = lose()

    @Test fun losingItIsNoEnd() {
        val safe = Safe("test")
        val locked = safe.lock("key")
        assertEquals("key", safe.open(locked))
        lose()
        assertNull(safe.open(locked))
        assertEquals("new", safe.open(safe.lock("new")))
    }
}
