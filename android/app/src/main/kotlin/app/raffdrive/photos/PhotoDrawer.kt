package app.raffdrive.photos

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.going.GoingDrawer
import app.raffdrive.going.more
import app.raffdrive.raff
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.uploads.title
import kotlinx.coroutines.launch

/** How far the photos are, from the line in More or from the note of the phone. */
@Composable
fun PhotoDrawer() {
    val raff = LocalContext.current.raff
    val photos = raff.photos
    val isShown by raff.showsPhotos.collectAsStateWithLifecycle()
    if (!isShown) return
    val state by photos.state.collectAsStateWithLifecycle(null)
    val now = state ?: return
    val resources = LocalResources.current
    val isDone = now.waiting == 0 && now.now.failed == 0
    GoingDrawer(
        if (isDone) stringResource(R.string.photos_all_done) else resources.title(now.now),
        now.now,
        { raff.showsPhotos.value = false },
        // All of them go to folders of the same kind, so the name says enough.
        { photos.uploads.list().map { it.copy(name = it.name.substringAfterLast('/')) } },
        if (isDone) stringResource(R.string.photos_next) else resources.more(now.now, LocalWords.current)
    ) { raff.life.launch { photos.uploads.tryAgain() } }
}

/** One press beside the right line must not stop what runs for hours. */
@Composable
internal fun StopDialog(waiting: Int, onClose: () -> Unit, stop: () -> Unit) = Dialog(
    stringResource(R.string.photos_stop_title),
    onClose,
    stringResource(R.string.photos_stop),
    {
        onClose()
        stop()
    },
    ButtonLook.Danger,
    no = stringResource(R.string.upload_keep)
) {
    if (waiting > 0) {
        Text(
            pluralStringResource(R.plurals.photos_not_yet, waiting, waiting),
            color = Look.colours.ink,
            style = Look.body
        )
    }
    Text(stringResource(R.string.photos_stop_text), color = Look.colours.mute, style = Look.body)
}
