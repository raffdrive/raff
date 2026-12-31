package app.raffdrive.uploads

import android.content.res.Resources
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.IfExists
import app.raffdrive.going.Going
import app.raffdrive.going.GoingDrawer
import app.raffdrive.going.GoingLine
import app.raffdrive.going.more
import app.raffdrive.raff
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MustChoose
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How many of how many, or what came of it. */
fun Resources.title(now: Going): String {
    fun some(plural: Int, count: Int) = getQuantityString(plural, count, count)
    return when {
        now.reading != null -> some(R.plurals.upload_reading, now.reading)
        !now.isOver -> getQuantityString(R.plurals.upload_now, now.all, now.done + now.same + now.skipped, now.all)
        now.done > 0 -> some(R.plurals.upload_done, now.done)
        now.folders > 0 && now.all == 0 -> some(R.plurals.upload_folders, now.folders)
        now.same > 0 -> getString(R.string.upload_nothing)
        else -> getString(R.string.upload_none)
    }
}

/**
 * What is on its way stands together in one line at the bottom, wherever somebody is. `folder` is the
 * one that is open.
 */
@Composable
fun UploadLine(folder: String?) {
    val raff = LocalContext.current.raff
    val uploads = raff.uploads
    val now by uploads.now.collectAsStateWithLifecycle()
    if (!now.isShown) return
    val resources = LocalResources.current
    var isStopping by rememberSaveable { mutableStateOf(false) }
    var showsAll by rememberSaveable { mutableStateOf(false) }
    val count = resources.title(now)
    // One file has a name, and that says more than "0 of 1".
    val name by produceState<String?>(null, now.all == 1) {
        value = if (now.all == 1) uploads.list(1).firstOrNull()?.name else null
    }
    val title = name ?: count
    val sizes = resources.more(now, LocalWords.current)
    val more = if (name != null && now.isOver) count else sizes

    // Nothing to do and nothing to read any more: it goes away by itself.
    if (now.isOver && now.failed == 0) {
        LaunchedEffect(Unit) {
            delay(6000)
            raff.life.launch { uploads.clear() }
        }
    }
    val failed = pluralStringResource(R.plurals.upload_failed, now.failed, now.failed)
    val part = if (now.isOver) {
        (now.done + now.same + now.folders).toFloat() / (now.all + now.folders)
    } else {
        now.part
    }
    // Most uploads are over in a moment. Nobody has to read about those.
    val isLong by produceState(false, now.isOver) {
        value = false
        delay(500)
        value = !now.isOver
    }
    // Whoever still has the folder open sees the files in it.
    val isSeen = remember(now.isOver) { now.isWhole && now.to.isNotEmpty() && now.to.all { it == folder } }
    val show = { showsAll = true }
    if (if (now.isOver) !isSeen else isLong) {
        GoingLine(title, more, part, now.isOver, (failed to show).takeIf { now.failed > 0 }, show) {
            if (!now.isOver && now.reading == null) {
                val does = stringResource(if (now.isPaused) R.string.upload_go_on else R.string.upload_pause)
                IconButton(if (now.isPaused) Icons.play else Icons.pause, does) {
                    raff.life.launch { if (now.isPaused) uploads.goOn() else uploads.pause() }
                }
            }
            IconButton(Icons.close, stringResource(if (now.isOver) R.string.close else R.string.upload_stop)) {
                if (now.isOver && now.failed == 0) raff.life.launch { uploads.clear() } else isStopping = true
            }
        }
    }

    if (isStopping && now.isOver && now.failed > 0) {
        Dialog(
            stringResource(R.string.upload_drop_title),
            { isStopping = false },
            stringResource(R.string.upload_drop),
            {
                isStopping = false
                raff.life.launch { uploads.cancel() }
            },
            ButtonLook.Danger,
            no = stringResource(R.string.upload_drop_not)
        ) { Text(failed, color = Look.colours.mute, style = Look.body) }
    }
    if (isStopping && !now.isOver) {
        Dialog(
            stringResource(R.string.upload_stop_title),
            { isStopping = false },
            stringResource(R.string.upload_stop),
            {
                isStopping = false
                raff.life.launch { uploads.cancel() }
            },
            ButtonLook.Danger,
            no = stringResource(R.string.upload_keep)
        ) { Text(stringResource(R.string.upload_stop_text), color = Look.colours.mute, style = Look.body) }
    }
    if (now.taken > 0 && now.reading == null) Taken(now) { how -> raff.life.launch { uploads.answer(how) } }
    if (showsAll) UploadDrawer(uploads, now) { showsAll = false }
}

/** These are there already. What should happen with them? */
@Composable
private fun Taken(now: Going, answer: (IfExists) -> Unit) {
    val names = now.takenNames
    val title = pluralStringResource(R.plurals.taken_title, now.taken, now.taken, names.firstOrNull() ?: "")
    // The server hears of it in a moment. A second tap is not a second answer.
    var isChosen by remember { mutableStateOf(false) }
    MustChoose(title) {
        if (now.taken > 1) {
            Text(
                LocalWords.current.line(names.take(3), ", ") + if (now.taken > 3) " …" else "",
                Modifier.padding(horizontal = 20.dp).padding(bottom = 8.dp),
                Look.colours.mute,
                style = Look.body
            )
        }
        val ways = listOf(
            Triple(IfExists.newVersion, Icons.versions, R.string.taken_new_version),
            Triple(IfExists.keepBoth, Icons.copy, R.string.taken_both),
            Triple(IfExists.skip, Icons.close, R.string.taken_skip)
        )
        for ((how, icon, says) in ways) {
            DrawerItem(icon, stringResource(says)) {
                if (!isChosen) answer(how)
                isChosen = true
            }
        }
    }
}

@Composable
private fun UploadDrawer(uploads: Uploads, now: Going, onClose: () -> Unit) {
    val life = LocalContext.current.raff.life
    GoingDrawer(LocalResources.current.title(now), now, onClose, uploads::list) {
        life.launch { uploads.tryAgain() }
    }
}
