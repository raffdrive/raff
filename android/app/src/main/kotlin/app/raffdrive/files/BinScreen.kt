package app.raffdrive.files

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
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
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.WordButton
import app.raffdrive.ui.explain
import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** What was deleted. Every drive has its own bin, for everybody who may delete something there. */
@Composable
fun BinScreen(back: () -> Unit) {
    val raff = LocalContext.current.raff
    val all by raff.files.drives.collectAsStateWithLifecycle()
    val drives = remember(all) { all.filter { may(it.level, Level.edit) } }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val drive = drives.find { if (chosen == null) it.isMine else it.id == chosen }
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.trash), back)
        if (drives.size > 1 && drive != null) DriveButton(drives, drive) { chosen = it }
        if (drive == null) Bones() else Bin(drive)
    }
}

@Composable
private fun nameOf(drive: Drive) = if (drive.isMine) stringResource(R.string.my_files) else drive.name

@Composable
private fun DriveButton(drives: List<Drive>, drive: Drive, choose: (String) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    val title = stringResource(R.string.trash_of)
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
private fun Bin(drive: Drive) {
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
    LaunchedEffect(bin.next) {
        val next = bin.next ?: return@LaunchedEffect
        // The rest comes shortly before somebody gets there.
        snapshotFlow { list.layoutInfo.run { visibleItemsInfo.lastOrNull()?.index ?: 0 } }
            .first { it > list.layoutInfo.totalItemsCount - 50 }
        quietly {
            val more = raff.answers.binAfter(drive.id, next)
            answer.now = answer.now?.let { more.copy(items = it.items + more.items) }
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
        items(bin.items, { it.id }) { item -> BinRow(item, drive, Modifier.animateItem()) { asked = item } }
        if (bin.next != null) item("bones") { Skeleton { Column { repeat(3) { RowBones(it) } } } }
    }

    asked?.let { item ->
        Drawer(item.name, { asked = null }, { TrashIcon(item) }) { close ->
            DrawerItem(Icons.again, stringResource(R.string.restore)) {
                close { raff.life.launch { raff.bringBack(answer, item) } }
            }
            if (mayEnd) {
                DrawerItem(Icons.bin, stringResource(R.string.delete), isDanger = true) { close { ending = item } }
            }
        }
    }
    ending?.let { item ->
        Confirm(
            stringResource(R.string.delete_title, item.name),
            stringResource(R.string.delete_text),
            stringResource(R.string.delete),
            { ending = null }
        ) {
            raff.login.api.delete<Unit>("trash/${item.id}")
            answer.without(item)
        }
    }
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
private fun BinRow(item: TrashItem, drive: Drive, modifier: Modifier, ask: () -> Unit) {
    val words = LocalWords.current
    val top = nameOf(drive)
    val hint = remember(item, words, top) {
        val date = words.short(Instant.parse(item.trashedAt).toEpochMilli())
        listOfNotNull(words.size(item.bytes).takeIf { !item.isFolder }, item.folder?.ifEmpty { top }, date)
            .joinToString(", ")
    }
    IconRow({ TrashIcon(item) }, item.name, modifier.clickable(onClick = ask), hint) {
        IconButton(Icons.more, stringResource(R.string.more, item.name), onClick = ask)
    }
}

private fun Answer<Trash>.without(item: TrashItem) {
    now = now?.let { bin -> bin.copy(items = bin.items.filter { it.id != item.id }) }
}

/** It goes out of the list at once. */
private suspend fun Raff.bringBack(answer: Answer<Trash>, item: TrashItem) {
    answer.without(item)
    try {
        val back = actions.bringBack(item.id)
        notices.tell(resources.getString(R.string.restored, back.name))
        quietly { files.askNow() }
    } catch (error: IOException) {
        notices.tell(resources.explain(error))
        answer.load()
    }
}

/** For what nobody can take back. */
@Composable
fun Confirm(title: String, text: String, yes: String, onClose: () -> Unit, act: suspend () -> Unit) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    var isBusy by remember { mutableStateOf(false) }
    var trouble by remember { mutableStateOf<String?>(null) }
    Dialog(title, onClose, yes, {
        isBusy = true
        scope.launch {
            try {
                act()
                onClose()
            } catch (error: IOException) {
                trouble = resources.explain(error)
            } finally {
                isBusy = false
            }
        }
    }, ButtonLook.Danger, isBusy) {
        Text(text, color = Look.colours.mute, style = Look.body)
        Trouble(trouble)
    }
}
