package app.raffdrive.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Level
import app.raffdrive.login.LocalAccount
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Choices
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.NameDialog
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.cover
import kotlinx.coroutines.withTimeoutOrNull

fun may(level: Level?, wanted: Level) = level != null && level >= wanted

/** Choose a folder, for what comes in or for what moves. Only folders are shown. */
@Composable
fun ChooseFolder(
    title: String,
    yes: String,
    onClose: () -> Unit,
    /** These cannot go into themselves. */
    without: Set<String> = emptySet(),
    start: List<Pair<String, String>> = emptyList(),
    /** They are in here already. */
    from: String? = null,
    onChosen: (id: String, name: String) -> Unit
) {
    val files = LocalContext.current.raff.files
    val myFiles = stringResource(R.string.my_files)
    val account = LocalAccount.current
    val all by files.drives.collectAsStateWithLifecycle()
    val shared by remember { files.list(Lists.Shared) }.collectAsStateWithLifecycle(files.shown(Lists.Shared.id))
    LaunchedEffect(Unit) { quietly { files.load(Lists.Shared) } }
    val drives = all.filter { may(it.level, Level.edit) }
    val others = shared?.lines.orEmpty().map { it.item }
        .filter { it.isFolder && may(it.level, Level.edit) && it.id !in without }
    val isOnlyMine = drives.size + others.size < 2
    // The folders down to this one. Empty means the list of all places: my files, shared drives, shared folders.
    val way = remember { mutableStateListOf(*start.toTypedArray()) }
    // Whoever has only one place does not have to choose it.
    var isReady by remember { mutableStateOf(start.isNotEmpty()) }
    LaunchedEffect(Unit) {
        if (!isReady && !files.hasOtherPlaces()) way += account.folder to myFiles
        isReady = true
    }
    var isNaming by rememberSaveable { mutableStateOf(false) }
    val here = way.lastOrNull()
    val back = { if (way.isEmpty() || (way.size == 1 && isOnlyMine)) onClose() else way.removeAt(way.lastIndex) }

    BackHandler(onBack = { back() })
    Column(Modifier.fillMaxSize().background(Look.colours.paper).cover()) {
        TopBar(title, { back() }, {
            IconButton(Icons.close, stringResource(R.string.cancel), tint = Look.colours.barInk, onClick = onClose)
        })
        var level: Level? = null
        if (!isReady) {
            Skeleton(Modifier.weight(1f)) { Column { repeat(4) { RowBones(it) } } }
        } else if (here == null) {
            Places(drives, others, Modifier.weight(1f)) { id, name -> way += id to name }
        } else {
            val (id, name) = here
            val listing by remember(id) { files.folder(id) }.collectAsStateWithLifecycle(files.shown(id))
            LaunchedEffect(id) { quietly { files.open(id) } }
            level = listing?.level
            val folders = listing?.let {
                it.copy(
                    lines = it.lines.filter { one ->
                        one.item.isFolder &&
                            one.item.id !in without
                    }
                )
            }
            FileList(
                folders,
                Choices(),
                Doing({ way += it.item.id to it.item.name }),
                { quietly { files.load(id) } },
                { Nothing(stringResource(R.string.no_folders_here), null) },
                Modifier.weight(1f),
                heading = {
                    Text(name, Modifier.weight(1f).padding(start = 16.dp), Look.colours.mute, style = Look.strong)
                    if (may(listing?.level, Level.edit)) {
                        IconButton(Icons.newFolder, stringResource(R.string.new_folder), tint = Look.colours.accent) {
                            isNaming = true
                        }
                    }
                }
            )
            if (isNaming) {
                NameDialog(stringResource(R.string.new_folder), stringResource(R.string.create), "", {
                    isNaming = false
                }) {
                    way += files.addFolder(id, it) to it
                }
            }
        }
        HorizontalDivider(color = Look.colours.line)
        val why = when {
            here != null && here.first == from -> R.string.is_here_already
            here != null && level != null && !may(level, Level.edit) -> R.string.may_not_add
            else -> null
        }
        if (why != null) {
            val style = Look.small.copy(textAlign = TextAlign.Center)
            Text(
                stringResource(why),
                Modifier.fillMaxWidth().padding(16.dp, 10.dp, 16.dp, 0.dp),
                Look.colours.mute,
                style = style
            )
        }
        Button(
            yes,
            Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp, 10.dp),
            ButtonLook.Main,
            isEnabled = here != null && here.first != from && may(level, Level.edit)
        ) { here?.let { (id, name) -> onChosen(id, name) } }
    }
}

/** May this person add something anywhere else than in their own files? If this phone never heard of it, it asks. */
private suspend fun Files.hasOtherPlaces(): Boolean {
    if (drivesOnceKnown().any { !it.isMine && may(it.level, Level.edit) }) return true
    val shared = asItIs(Lists.Shared.id) ?: withTimeoutOrNull(1500) {
        quietly { load(Lists.Shared) }
        asItIs(Lists.Shared.id)
    }
    return shared?.lines.orEmpty().any { it.item.isFolder && may(it.item.level, Level.edit) }
}

/** Everywhere that somebody may add something. */
@Composable
private fun Places(drives: List<Drive>, others: List<Entry>, modifier: Modifier, go: (String, String) -> Unit) {
    val myFiles = stringResource(R.string.my_files)
    val (mine, shared) = drives.partition { it.isMine }
    Column(modifier.verticalScroll(rememberScrollState())) {
        for (drive in mine) MoreRow(Icons.files, myFiles) { go(drive.folder, myFiles) }
        if (shared.isNotEmpty()) {
            Section(stringResource(R.string.shared_drives), Modifier.padding(start = 16.dp))
            for (drive in shared) MoreRow(Icons.drive, drive.name) { go(drive.folder, drive.name) }
        }
        if (others.isNotEmpty()) {
            Section(stringResource(R.string.shared), Modifier.padding(start = 16.dp))
            for (folder in others) MoreRow(Icons.shared, folder.name) { go(folder.id, folder.name) }
        }
    }
}
