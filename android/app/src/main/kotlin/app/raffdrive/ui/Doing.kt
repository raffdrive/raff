package app.raffdrive.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import app.raffdrive.Raff
import app.raffdrive.net.Refused
import app.raffdrive.raff
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * What somebody changes on a screen. One after the other, and all of it happens, also when they leave
 * right away. If something does not work then, a line says so, wherever they are.
 */
class Doing(private val raff: Raff) {
    var isBusy by mutableStateOf(false)
        private set
    var trouble by mutableStateOf<String?>(null)
        private set
    private val turn = Mutex()

    private var isSeen = true

    /** The part of the screen that asked is gone. */
    fun leave() {
        isSeen = false
    }

    /** `done` is only for the screen, if it is still there. */
    fun start(done: () -> Unit = {}, act: suspend () -> Unit) = raff.life.launch(Dispatchers.Main.immediate) {
        turn.withLock {
            isBusy = true
            try {
                act()
                trouble = null
                if (isSeen) done()
            } catch (error: IOException) {
                // Whoever does not want to show who they are has changed their mind.
                val isLeft = error is Refused && error.status == 428
                trouble = if (isLeft) null else raff.resources.explain(error)
                if (!isSeen) trouble?.let { raff.notices.tell(it) }
            } finally {
                isBusy = false
            }
        }
    }
}

@Composable
fun rememberDoing(): Doing {
    val raff = LocalContext.current.raff
    val doing = remember { Doing(raff) }
    DisposableEffect(doing) { onDispose(doing::leave) }
    return doing
}
