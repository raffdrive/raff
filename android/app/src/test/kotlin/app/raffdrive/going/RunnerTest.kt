package app.raffdrive.going

import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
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
}
