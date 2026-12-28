package app.raffdrive.going

import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class RunnerTest {
    private val life = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val here = AtomicInteger()
    private val most = AtomicInteger()
    private val left = AtomicInteger()
    private val runner = Runner(life, {}) {
        most.accumulateAndGet(here.incrementAndGet(), Math::max)
        try {
            while (left.get() > 0) {
                left.decrementAndGet()
                delay(1)
            }
        } finally {
            here.decrementAndGet()
        }
        true
    }

    @After fun stop() = life.cancel()

    @Test fun nothingIsForgottenAndNothingRunsTwice() = runBlocking {
        List(8) {
            launch(Dispatchers.Default) {
                repeat(200) {
                    left.incrementAndGet()
                    runner.begin()
                    if (it % 7 == 0) runner.stop()
                }
                runner.begin()
            }
        }.forEach { it.join() }
        runner.begin().join()
        assertEquals(0, left.get())
        assertEquals(1, most.get())
        assertFalse(runner.isRunning)
    }

    @Test fun afterStoppingItBeginsAgain() = runBlocking {
        left.set(1_000_000)
        runner.begin()
        runner.stop()
        left.set(3)
        runner.begin().join()
        assertEquals(0, left.get())
    }

    /** One that is stopped still has to put things away. Whoever comes after it waits for that, also through others. */
    @Test fun nobodyOvertakesOneThatStops() = runBlocking {
        val slow = Runner(life, {}) {
            most.accumulateAndGet(here.incrementAndGet(), Math::max)
            try {
                delay(20)
            } finally {
                withContext(NonCancellable) { delay(100) }
                here.decrementAndGet()
            }
            true
        }
        slow.begin()
        delay(10)
        val first = launch(Dispatchers.Default) { slow.stop() }
        delay(10)
        slow.begin()
        slow.stop()
        assertEquals("after a stop nothing runs", 0, here.get())
        slow.begin().join()
        first.join()
        assertEquals(1, most.get())
    }
}
