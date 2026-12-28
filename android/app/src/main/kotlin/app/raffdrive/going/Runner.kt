package app.raffdrive.going

import android.database.SQLException
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.yield

/** Work that is never done twice at the same moment, and goes on for as long as there is something to do. */
class Runner(
    private val life: CoroutineScope,
    /** The phone is full, so nothing can be written down. It tries again after a while. */
    private val onFull: () -> Unit,
    /** Does everything that is there. False if it makes no sense to look for more. */
    private val work: suspend () -> Boolean
) {
    private var running: Job? = null

    /** More came, maybe after the last look. */
    private var isWanted = false

    val isRunning get() = synchronized(this) { running?.isActive == true }

    fun begin(): Job = synchronized(this) {
        isWanted = true
        val old = running
        if (old?.isActive == true) return old
        // It begins at once, so stopping it cannot skip the wait: when it is over, all before it are too.
        life.launch(start = CoroutineStart.UNDISPATCHED) {
            withContext(NonCancellable) { old?.join() }
            yield()
            run()
        }.also { running = it }
    }

    suspend fun stop() {
        synchronized(this) { running }?.cancelAndJoin()
    }

    private suspend fun run() {
        val me = currentCoroutineContext().job
        do {
            synchronized(this) { isWanted = false }
            val goesOn = try {
                work()
            } catch (error: SQLException) {
                Log.w("Raff", "cannot write", error)
                onFull()
                delay(PAUSE)
                synchronized(this) { isWanted = true }
                true
            }
            val isOver = synchronized(this) { !(isWanted && goesOn).also { if (!it && running === me) running = null } }
        } while (!isOver)
    }

    private companion object {
        const val PAUSE = 10_000L
    }
}
