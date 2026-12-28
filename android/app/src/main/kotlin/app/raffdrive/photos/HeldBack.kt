package app.raffdrive.photos

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import kotlinx.coroutines.launch

/** Says it once when somebody opens the app. After that it stands with the photos until they looked at it. */
@Composable
fun SayHeldBack() {
    val raff = LocalContext.current.raff
    val resources = LocalResources.current
    val held by raff.photos.held.collectAsStateWithLifecycle(null)
    var asksWhy by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(held) {
        val now = held?.takeIf { !it.isTold } ?: return@LaunchedEffect
        val text = resources.getString(R.string.photos_held_title) + ". " +
            resources.getQuantityString(R.plurals.photos_held, now.count, now.count)
        raff.notices.tell(text, resources.getString(R.string.why)) { asksWhy = true }
        raff.photos.toldHeld()
    }
    held?.takeIf { asksWhy }?.let { HeldDialog(it) { asksWhy = false } }
}

/** Why it happened, and what helps on this phone. */
@Composable
internal fun HeldDialog(held: Held, onClose: () -> Unit) {
    val context = LocalContext.current
    val mayStop = remember { context.mayStop() }
    fun close() {
        onClose()
        context.raff.life.launch { context.raff.photos.forgetHeld() }
    }
    Dialog(
        stringResource(R.string.photos_held_title),
        ::close,
        stringResource(if (mayStop) R.string.photos_allow_background else R.string.phone_settings),
        {
            close()
            if (mayStop) context.askToRunInBackground() else context.openSettings()
        },
        no = stringResource(R.string.close)
    ) {
        val long =
            stringResource(
                R.string.photos_held_long,
                LocalWords.current.roughly((System.currentTimeMillis() - held.since) / 1000)
            )
        Text(long, color = Look.colours.ink, style = Look.body)
        Text(stringResource(R.string.photos_held_text), color = Look.colours.mute, style = Look.body)
    }
}
