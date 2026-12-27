package app.raffdrive.net

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Test

class AnswerTest {
    /** Somebody sets a password while an older question is still on its way. */
    @Test fun anOldAnswerNeverReplacesAChange() = runBlocking {
        val old = CompletableDeferred<String>()
        var asked = 0
        val answer = Answer {
            asked += 1
            if (asked == 1) old.await() else "Set"
        }
        val loading = launch { answer.load() }
        yield()
        answer.now = "Set"
        old.complete("Not set")
        loading.join()
        assertEquals("Set", answer.now)
        assertEquals(2, asked)
    }
}
