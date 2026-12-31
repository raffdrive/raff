package app.raffdrive.files

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Found
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.StorageParts
import app.raffdrive.raff
import app.raffdrive.store.Line
import app.raffdrive.store.Listed
import app.raffdrive.ui.Bone
import app.raffdrive.ui.Choices
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.OneOf
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Sort
import app.raffdrive.ui.SpaceBar
import app.raffdrive.ui.SpacePart
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.explain
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map

/** What takes the space of a drive, the biggest first. */
@Composable
fun StorageScreen(open: (Place) -> Unit, back: () -> Unit) {
    val files = LocalContext.current.raff.files
    val all by files.drives.collectAsStateWithLifecycle()
    val drives = remember(all) { all.filter { may(it.level, Level.edit) } }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    val drive = drives.find { if (chosen == null) it.isMine else it.id == chosen }
    Column(Modifier.fillMaxSize()) {
        val picked = remember(drive?.id) { Picked() }
        val bar = @Composable { TopBar(stringResource(R.string.storage), back) }
        if (drive == null) {
            bar()
            Skeleton { Column { repeat(8) { RowBones(it) } } }
        } else {
            key(drive.id) { Biggest(drive, drives, picked, open, bar) { chosen = it } }
        }
    }
}

@Composable
private fun Biggest(
    drive: Drive,
    drives: List<Drive>,
    picked: Picked,
    open: (Place) -> Unit,
    bar: @Composable () -> Unit,
    choose: (String) -> Unit
) {
    val raff = LocalContext.current.raff
    val resources = LocalResources.current
    val answer = remember { raff.answers.storage(drive.id) }
    var isFolders by rememberSaveable { mutableStateOf(false) }
    val parts = answer.now
    val first = remember(parts, isFolders) { parts?.run { if (isFolders) folders else files }?.map(::lineOf) }
    val lines by remember(first) {
        flow {
            val found = parts?.run { files + folders } ?: return@flow
            // How much is in a folder is only of interest here.
            raff.files.keep(found.map { if (it.isFolder) it.copy(bytes = 0) else it })
            val sizes = found.associate { it.id to it.bytes }
            val live = raff.files.live(first.orEmpty())
            emitAll(
                live.map { all ->
                    all.map { line ->
                        val inside = sizes[line.item.id].takeIf { line.item.isFolder } ?: return@map line
                        line.copy(item = line.item.copy(bytes = inside))
                    }
                }
            )
        }
    }.collectAsStateWithLifecycle(first)
    LaunchedEffect(answer) { answer.load() }
    // Something of it is gone. Once the server knows it too, it says what is left.
    if (lines.orEmpty().size < first.orEmpty().size) {
        LaunchedEffect(answer) { raff.files.news.collect { answer.load() } }
    }
    PickBar(picked, lines.orEmpty(), null, bar)
    FileList(
        lines?.let { Listing(it, drive.level, true) },
        Choices(sort = Sort.Largest),
        doing(lines.orEmpty(), picked, open),
        { answer.load() },
        { Nothing(stringResource(if (isFolders) R.string.empty_storage_folders else R.string.empty_storage), null) },
        trouble = answer.trouble?.let { resources.explain(it) },
        heading = {
            val sides = listOf(false to stringResource(R.string.files), true to stringResource(R.string.folders))
            Column(Modifier.padding(16.dp, 4.dp, 16.dp, 8.dp), Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.storage_biggest), color = Look.colours.mute, style = Look.body)
                OneOf(sides, isFolders) { isFolders = it }
            }
        }
    ) {
        whole("parts") {
            Column {
                if (drives.size > 1) DriveButton(stringResource(R.string.storage_of), drives, drive, choose)
                if (parts != null || answer.trouble == null) Parts(drive, parts) { open(Place.Bin(drive.id)) }
            }
        }
    }
}

private fun lineOf(it: Found) = Line(entry(it), Listed("storage", 0, it.id, it.folder?.name, null, null, false, null))

/** All of it as one bar: what is used by what, and what is free. */
@Composable
private fun Parts(drive: Drive, parts: StorageParts?, openBin: () -> Unit) {
    val words = LocalWords.current
    val panel = Modifier.fillMaxWidth().padding(16.dp, 12.dp).background(Look.colours.panel, Look.panel).padding(16.dp)
    if (parts == null) {
        return Skeleton {
            // As high as what comes.
            Column(panel) {
                Bone(Modifier.padding(vertical = 4.dp).size(180.dp, 18.dp))
                Bone(Modifier.padding(top = 12.dp, bottom = 8.dp).fillMaxWidth().height(12.dp), CircleShape)
                repeat(if (drive.limitBytes == null) 3 else 4) {
                    Box(Modifier.height(if (it == 2) 48.dp else 32.dp), Alignment.CenterStart) {
                        Bone(Modifier.fillMaxWidth(0.6f).height(14.dp))
                    }
                }
            }
        }
    }
    val used = parts.usedBytes
    val limit = drive.limitBytes
    val pieces = listOf(
        SpacePart(stringResource(R.string.files), parts.fileBytes, Look.colours.accent),
        SpacePart(stringResource(R.string.old_versions), parts.versionBytes, Look.colours.second),
        SpacePart(stringResource(R.string.trash), parts.trashBytes, Look.colours.mute, openBin)
    )
    // Somebody can be above their limit.
    val free = limit?.let { maxOf(it - used, 0) }
    Column(panel) {
        Text(
            limit?.let { stringResource(R.string.used_of, words.size(used), words.size(it)) }
                ?: stringResource(R.string.used_only, words.size(used)),
            Modifier.semantics { heading() },
            Look.colours.ink,
            style = Look.subtitle
        )
        SpaceBar(pieces, Modifier.padding(top = 12.dp), free, maxOf(limit ?: 0, used))
        if (parts.versionBytes > 0) {
            Text(
                stringResource(R.string.old_versions_text),
                Modifier.padding(top = 8.dp),
                Look.colours.mute,
                style = Look.small
            )
        }
    }
}
