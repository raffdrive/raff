package app.raffdrive.login

import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Look
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.updateAndGet

/**
 * Before something important, the server wants to know again who holds this phone. The browser asks
 * that, like at a login, so every way to log in works. See `server/api/src/apps.rs`.
 */
class Proof {
    val waiting = MutableStateFlow<CompletableDeferred<Boolean>?>(null)

    /** False if somebody changed their mind. */
    suspend fun ask(): Boolean {
        val answer = checkNotNull(waiting.updateAndGet { it ?: CompletableDeferred() })
        return try {
            answer.await()
        } finally {
            waiting.compareAndSet(answer, null)
        }
    }

    fun answer(isProved: Boolean) {
        waiting.value?.complete(isProved)
    }
}

/** Shows a page of the server in the browser, which comes back to this app. */
val LocalBrowser = compositionLocalOf<(Uri) -> Unit> { error("no browser yet") }

@Composable
fun ProveDialog() {
    val raff = LocalContext.current.raff
    val login = raff.login
    val none = stringResource(R.string.login_no_browser)
    val waiting by login.proof.waiting.collectAsStateWithLifecycle()
    if (waiting == null) return
    val browser = LocalBrowser.current
    val doing = rememberDoing()

    fun go() = doing.start {
        try {
            browser(login.leaveToProve())
        } catch (_: ActivityNotFoundException) {
            raff.notices.tell(none)
        }
    }
    Dialog(
        stringResource(R.string.prove_title),
        { login.proof.answer(false) },
        stringResource(R.string.go_on),
        ::go,
        isBusy = doing.isBusy
    ) {
        Text(stringResource(R.string.prove_text), color = Look.colours.ink, style = Look.body)
        Trouble(doing.trouble)
    }
}
