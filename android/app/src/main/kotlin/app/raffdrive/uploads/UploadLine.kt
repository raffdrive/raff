package app.raffdrive.uploads

import android.content.res.Resources
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.IfExists
import app.raffdrive.raff
import app.raffdrive.store.Upload
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.Words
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

/** How much, how fast and how long, or why it stands still. */
fun Resources.more(now: Going, words: Words): String {
    fun some(plural: Int, count: Int) = getQuantityString(plural, count, count)
    val size = getString(R.string.upload_size, words.size(now.arrived), words.size(now.bytes))
    return when {
        now.isOver -> listOfNotNull(
            now.same.takeIf { it in 1..<now.all }?.let { some(R.plurals.upload_same, it) },
            now.skipped.takeIf { it > 0 }?.let { some(R.plurals.upload_skipped, it) }
        ).joinToString(", ")

        now.reading != null -> ""

        now.isPaused -> "${getString(R.string.upload_paused)}, $size"

        now.isWaiting -> "${getString(R.string.upload_offline)}, $size"

        else -> listOfNotNull(
            size,
            now.speed?.let { getString(R.string.upload_speed, words.size(it)) },
            now.secondsLeft?.let { getString(R.string.upload_left, words.roughly(it)) }
        ).joinToString(", ")
    }
}

/** What is on its way stands together in one line at the bottom, wherever somebody is. */
@Composable
fun UploadLine(isLast: Boolean) {
    val raff = LocalContext.current.raff
    val uploads = raff.uploads
    val now by uploads.now.collectAsStateWithLifecycle()
    if (!now.isShown) return
    val resources = LocalResources.current
    var isStopping by rememberSaveable { mutableStateOf(false) }
    var showsFailed by rememberSaveable { mutableStateOf(false) }
    val title = resources.title(now)
    val more = resources.more(now, LocalWords.current)

    // Nothing to do and nothing to read any more: it goes away by itself.
    if (now.isOver && now.failed == 0) {
        LaunchedEffect(Unit) {
            delay(6000)
            raff.life.launch { uploads.clear() }
        }
    }
    HorizontalDivider(color = Look.colours.line)
    Column(
        Modifier.fillMaxWidth().background(Look.colours.paper)
            .then(if (isLast) Modifier.navigationBarsPadding() else Modifier).padding(bottom = 12.dp)
    ) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(
                Modifier.weight(1f).padding(vertical = 6.dp).clearAndSetSemantics {
                    contentDescription = title
                    stateDescription = more
                    if (!now.isOver) progressBarRangeInfo = ProgressBarRangeInfo(now.part, 0f..1f)
                }
            ) {
                Text(title, color = Look.colours.ink, style = Look.strong)
                if (more.isNotEmpty()) {
                    Text(
                        more,
                        color = Look.colours.mute,
                        style = Look.small,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            if (!now.isOver && now.reading == null) {
                val name = stringResource(if (now.isPaused) R.string.upload_go_on else R.string.upload_pause)
                IconButton(if (now.isPaused) Icons.play else Icons.pause, name) {
                    raff.life.launch { if (now.isPaused) uploads.goOn() else uploads.pause() }
                }
            }
            IconButton(Icons.close, stringResource(if (now.isOver) R.string.close else R.string.upload_stop)) {
                if (now.isOver) raff.life.launch { uploads.clear() } else isStopping = true
            }
        }
        if (now.failed > 0) {
            Button(
                pluralStringResource(R.plurals.upload_failed, now.failed, now.failed),
                Modifier.padding(start = 4.dp),
                ButtonLook.PlainDanger
            ) { showsFailed = true }
        }
        Mosaic(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
            if (now.isOver) (now.finished - now.failed + now.folders).toFloat() / (now.all + now.folders) else now.part
        }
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
    if (showsFailed) {
        FailedDrawer(uploads, now) { showsFailed = false }
    }
}

/** These are there already. What should happen with them? */
@Composable
private fun Taken(now: Going, answer: (IfExists) -> Unit) {
    val names = now.takenNames
    val title = pluralStringResource(R.plurals.taken_title, now.taken, now.taken, names.firstOrNull() ?: "")
    // Whoever closes it changes nothing.
    var chosen by rememberSaveable { mutableStateOf(IfExists.skip) }
    Drawer(title, { answer(chosen) }) { close ->
        if (now.taken > 1) {
            Text(
                names.take(3).joinToString(", ") + if (now.taken > 3) " …" else "",
                Modifier.padding(horizontal = 20.dp).padding(bottom = 8.dp),
                Look.colours.mute,
                style = Look.body
            )
        }
        val ways = listOf(
            Triple(IfExists.newVersion, Icons.versions, R.string.taken_new_version to R.string.taken_new_version_hint),
            Triple(IfExists.keepBoth, Icons.copy, R.string.taken_both to R.string.taken_both_hint),
            Triple(IfExists.skip, Icons.close, R.string.taken_skip to R.string.taken_skip_hint)
        )
        for ((how, icon, says) in ways) {
            DrawerItem(icon, stringResource(says.first), stringResource(says.second)) {
                chosen = how
                close {}
            }
        }
    }
}

/** Which ones did not work, and why. */
@Composable
fun FailedDrawer(uploads: Uploads, now: Going, onClose: () -> Unit) {
    val life = LocalContext.current.raff.life
    val failed by produceState(emptyList<Upload>(), now.failed) { value = uploads.failed() }
    Drawer(pluralStringResource(R.plurals.upload_failed, now.failed, now.failed), onClose) { close ->
        Button(stringResource(R.string.try_again), Modifier.fillMaxWidth().padding(20.dp, 8.dp)) {
            close { life.launch { uploads.tryAgain() } }
        }
        for (it in failed) DrawerItem(Icons.failed, it.path, it.why) {}
    }
}
