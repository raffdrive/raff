package app.raffdrive.downloads

import android.Manifest.permission.WRITE_EXTERNAL_STORAGE
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.going.FailedDrawer
import app.raffdrive.going.GoingLine
import app.raffdrive.going.more
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What is on its way to this phone stands together in one line, like the uploads. */
@Composable
fun DownloadLine(isLast: Boolean) {
    val context = LocalContext.current
    val raff = context.raff
    val downloads = raff.downloads
    val now by downloads.now.collectAsStateWithLifecycle()
    if (!now.isShown) return
    val resources = LocalResources.current
    val noApp = stringResource(R.string.no_app)
    var isStopping by rememberSaveable { mutableStateOf(false) }
    var showsFailed by rememberSaveable { mutableStateOf(false) }

    // Nothing to do and nothing to read any more: it goes away by itself.
    if (now.isOver && now.failed == 0) {
        LaunchedEffect(Unit) {
            delay(8000)
            raff.life.launch { downloads.clear() }
        }
    }
    val failed = pluralStringResource(R.plurals.download_failed, now.failed, now.failed)
    val part = if (now.isOver) now.done.toFloat() / now.all.coerceAtLeast(1) else now.part
    GoingLine(
        resources.brought(now),
        resources.more(now, LocalWords.current),
        part,
        now.isOver,
        isLast,
        (failed to { showsFailed = true }).takeIf { now.failed > 0 }
    ) {
        if (now.isOver && now.saved > 0) {
            Button(stringResource(R.string.download_show), look = ButtonLook.Plain) {
                try {
                    context.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
                } catch (_: ActivityNotFoundException) {
                    raff.notices.tell(noApp)
                }
            }
        }
        IconButton(Icons.close, stringResource(if (now.isOver) R.string.close else R.string.download_stop)) {
            if (now.isOver) raff.life.launch { downloads.clear() } else isStopping = true
        }
    }
    if (isStopping && !now.isOver) {
        Dialog(
            stringResource(R.string.download_stop_title),
            { isStopping = false },
            stringResource(R.string.download_stop),
            {
                isStopping = false
                raff.life.launch {
                    raff.kept.stop()
                    downloads.clear()
                }
            },
            ButtonLook.Danger,
            no = stringResource(R.string.download_go_on)
        ) { Text(stringResource(R.string.download_stop_text), color = Look.colours.mute, style = Look.body) }
    }
    if (showsFailed) {
        val some by produceState(emptyList<Pair<String, String?>>(), now.failed) {
            value = downloads.failed().map { it.name to it.why }
        }
        FailedDrawer(failed, some, { showsFailed = false }) { raff.life.launch { downloads.tryAgain() } }
    }
}

/** Before Android 10, the phone asks once whether this app may save something for others. */
@Composable
fun MaySave() {
    val raff = LocalContext.current.raff
    val wanted by raff.actions.toSave.collectAsStateWithLifecycle()
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { isAllowed ->
        raff.actions.maySave(isAllowed)
    }
    if (wanted != null) LaunchedEffect(wanted) { ask.launch(WRITE_EXTERNAL_STORAGE) }
}
