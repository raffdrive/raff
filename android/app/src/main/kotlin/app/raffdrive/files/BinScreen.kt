package app.raffdrive.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Trash
import app.raffdrive.api.models.TrashItem
import app.raffdrive.net.Answer
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.WordButton
import app.raffdrive.ui.explain
import app.raffdrive.ui.rememberDoing
import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** What was deleted. Every drive has its own bin, for everybody who may delete something there. */
@Composable
fun BinScreen(of: String?, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val all by raff.files.drives.collectAsStateWithLifecycle()
    val drives = remember(all) { all.filter { may(it.level, Level.edit) } }
    var chosen by rememberSaveable { mutableStateOf(of) }
    val drive = drives.find { if (chosen == null) it.isMine else it.id == chosen }
    val picked = remember(drive?.id) { Picked() }
    Column(Modifier.fillMaxSize()) {
        if (drive != null && picked.isOn) PickedBar(drive, picked) else TopBar(stringResource(R.string.trash), back)
        if (drives.size > 1 &&
            drive != null
        ) {
            DriveButton(stringResource(R.string.trash_of), drives, drive) { chosen = it }
        }
        if (drive == null) Bones() else Bin(drive, picked)
    }
}

/** What can be done with everything that somebody picked in the bin. */
@Composable
private fun PickedBar(drive: Drive, picked: Picked) {
    val raff = LocalContext.current.raff
    val answer = remember(drive.id) { raff.answers.bin(drive.id) }
    val chosen = answer.now?.items.orEmpty().filter { it.id in picked.ids }
    var isEnding by remember { mutableStateOf(false) }
    val doing = rememberDoing()
    if (chosen.isEmpty()) LaunchedEffect(Unit) { picked.clear() }
    BackHandler { picked.clear() }
    val ink = Look.colours.barInk
    TopBar(pluralStringResource(R.plurals.selected, chosen.size, chosen.size), picked::clear, {
        if (chosen.size < answer.now?.items.orEmpty().size || answer.now?.next != null) {
            IconButton(Icons.all, stringResource(R.string.select_all), tint = ink) {
                // Also what is further down and not here yet.
                doing.start {
                    while (answer.now?.next != null) raff.bringMore(drive.id, answer)
                    if (picked.isOn) picked.take(answer.now?.items.orEmpty().map { it.id })
                }
            }
        }
        IconButton(Icons.again, stringResource(R.string.restore), tint = ink) {
            raff.life.launch { raff.bringBack(answer, chosen) }
            picked.clear()
        }
        if (may(drive.level, Level.manage)) {
            IconButton(Icons.bin, stringResource(R.string.delete), tint = ink) { isEnding = true }
        }
    }, back = Icons.close to stringResource(R.string.unselect))
    if (isEnding) End(answer, chosen) { isEnding = false }
}

/** Asks once more, because nobody can take this back. */
@Composable
private fun End(answer: Answer<Trash>, items: List<TrashItem>, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    // While it works they go out of the list one after the other, and the question stays the same.
    val all = remember { items }
    Confirm(
        pluralStringResource(R.plurals.delete_title, all.size, all.size, all.firstOrNull()?.name.orEmpty()),
        stringResource(R.string.delete_text),
        stringResource(R.string.delete),
        onClose
    ) {
        // Some can be gone already, if it did not work the first time.
        val left = answer.now?.items.orEmpty().map { it.id }.toSet()
        for (item in all.filter { it.id in left }) {
            raff.login.api.delete<Unit>("trash/${item.id}")
            answer.without(item)
        }
    }
}

@Composable
private fun nameOf(drive: Drive) = if (drive.isMine) stringResource(R.string.my_files) else drive.name

/** Which drive a screen is about. */
@Composable
fun DriveButton(title: String, drives: List<Drive>, drive: Drive, choose: (String) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    WordButton(nameOf(drive), title, Modifier.padding(horizontal = 4.dp)) { isOpen = true }
    if (isOpen) {
        Drawer(title, { isOpen = false }) { close ->
            for (one in drives) {
                val icon = if (one.isMine) Icons.files else Icons.drive
                DrawerItem(icon, nameOf(one), isChosen = one.id == drive.id) { close { choose(one.id) } }
            }
        }
    }
}

@Composable
private fun Bones() = Skeleton { Column { repeat(8) { RowBones(it) } } }

@Composable
private fun Bin(drive: Drive, picked: Picked) {
    val raff = LocalContext.current.raff
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val answer = remember(drive.id) { raff.answers.bin(drive.id) }
    LaunchedEffect(answer) { answer.load() }
    val bin = answer.now
    val trouble = answer.trouble
    if (bin == null) {
        if (trouble == null) return Bones()
        return Nothing(resources.explain(trouble), null, isTrouble = true) {
            Button(stringResource(R.string.try_again)) { scope.launch { answer.load() } }
        }
    }
    if (bin.items.isEmpty()) {
        return Nothing(
            stringResource(R.string.empty_trash),
            pluralStringResource(R.plurals.empty_trash_text, bin.days, bin.days)
        )
    }

    var asked by remember { mutableStateOf<TrashItem?>(null) }
    var ending by remember { mutableStateOf<TrashItem?>(null) }
    var isEmptying by remember { mutableStateOf(false) }
    val mayEnd = may(drive.level, Level.manage)
    val list = rememberLazyListState()
    var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(bin.next, tries) {
        if (bin.next == null) return@LaunchedEffect
        if (tries > 0) delay(3000)
        // The rest comes shortly before somebody gets there.
        snapshotFlow { list.layoutInfo.run { visibleItemsInfo.lastOrNull()?.index ?: 0 } }
            .first { it > list.layoutInfo.totalItemsCount - 50 }
        try {
            raff.bringMore(drive.id, answer)
            tries = 0
        } catch (_: IOException) {
            tries += 1
        }
    }
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(bottom = 24.dp)) {
        item("head") {
            Column(Modifier.padding(16.dp, 12.dp, 16.dp, 8.dp), Arrangement.spacedBy(10.dp)) {
                Text(
                    pluralStringResource(R.plurals.trash_text, bin.days, bin.days),
                    color = Look.colours.mute,
                    style = Look.body
                )
                if (mayEnd) {
                    Button(stringResource(R.string.trash_empty), look = ButtonLook.Danger) {
                        isEmptying = true
                    }
                }
            }
        }
        items(bin.items, { it.id }) { item -> BinRow(item, drive, picked, Modifier.animateItem()) { asked = item } }
        if (bin.next != null) item("bones") { Skeleton { Column { repeat(3) { RowBones(it) } } } }
    }

    asked?.let { item ->
        Drawer(item.name, { asked = null }, { TrashIcon(item) }) { close ->
            DrawerItem(Icons.again, stringResource(R.string.restore)) {
                close { raff.life.launch { raff.bringBack(answer, listOf(item)) } }
            }
            if (mayEnd) {
                DrawerItem(Icons.bin, stringResource(R.string.delete), isDanger = true) { close { ending = item } }
            }
        }
    }
    ending?.let { End(answer, listOf(it)) { ending = null } }
    if (isEmptying) {
        Confirm(
            stringResource(R.string.trash_empty_title),
            stringResource(R.string.trash_empty_text),
            stringResource(R.string.trash_empty),
            { isEmptying = false }
        ) {
            raff.login.api.delete<Unit>("drives/${drive.id}/trash")
            answer.load()
        }
    }
}

@Composable
private fun TrashIcon(item: TrashItem) = FileIcon(item.isFolder, kindOf(item.name, item.fileKind), Modifier.size(42.dp))

@Composable
private fun BinRow(item: TrashItem, drive: Drive, picked: Picked, modifier: Modifier, ask: () -> Unit) {
    val words = LocalWords.current
    val top = nameOf(drive)
    val hint = remember(item, words, top) {
        val date = words.short(Instant.parse(item.trashedAt).toEpochMilli())
        val parts = listOfNotNull(words.size(item.bytes).takeIf { !item.isFolder }, item.folder?.ifEmpty { top }, date)
        words.line(parts, ", ")
    }
    val isPicked = item.id in picked.ids
    val press = Modifier.background(if (isPicked) Look.colours.selected else Color.Transparent)
        .combinedClickable(onLongClick = { picked.turn(item.id) }) { if (picked.isOn) picked.turn(item.id) else ask() }
        .semantics { if (picked.isOn) selected = isPicked }
    val icon = @Composable {
        Box {
            TrashIcon(item)
            if (isPicked) Check()
        }
    }
    IconRow(icon, item.name, modifier.then(press), hint) {
        if (picked.isOn) {
            Spacer(Modifier.size(48.dp))
        } else {
            IconButton(Icons.more, stringResource(R.string.more, item.name), onClick = ask)
        }
    }
}

private fun Answer<Trash>.without(item: TrashItem) {
    now = now?.let { bin -> bin.copy(items = bin.items.filter { it.id != item.id }) }
}

/** The next part of a long bin. */
private suspend fun Raff.bringMore(drive: String, answer: Answer<Trash>) {
    val next = answer.now?.next ?: return
    val more = answers.binAfter(drive, next)
    // Somebody else can have brought it meanwhile.
    answer.now = answer.now?.let { if (it.next == next) more.copy(items = it.items + more.items) else it }
}

/** They go out of the list at once. */
private suspend fun Raff.bringBack(answer: Answer<Trash>, items: List<TrashItem>) {
    items.forEach(answer::without)
    try {
        val name = items.map { actions.bringBack(it.id).name }.first()
        notices.tell(resources.getQuantityString(R.plurals.restored, items.size, items.size, name))
        quietly { files.askNow() }
    } catch (error: IOException) {
        notices.tell(resources.explain(error))
        answer.load()
    }
}

/** For what nobody can take back. */
@Composable
fun Confirm(
    title: String,
    text: String,
    yes: String,
    onClose: () -> Unit,
    look: ButtonLook = ButtonLook.Danger,
    act: suspend () -> Unit
) {
    val doing = rememberDoing()
    Dialog(title, onClose, yes, {
        doing.start(onClose, act)
    }, look, doing.isBusy, trouble = doing.trouble) {
        Text(text, color = Look.colours.mute, style = Look.body)
    }
}
