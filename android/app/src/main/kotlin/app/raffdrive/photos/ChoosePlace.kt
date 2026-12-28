package app.raffdrive.photos

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.files.ChooseFolder
import app.raffdrive.files.RowBones
import app.raffdrive.files.quietly
import app.raffdrive.login.LocalAccount
import app.raffdrive.raff
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import kotlinx.coroutines.launch

/** What counts as soon as the folder is chosen. */
data class Placing(val choice: PhotoChoice, val isElsewhere: Boolean = false)

/** No folder comes from nowhere: somebody creates one with a press, or takes one of theirs. */
@Composable
fun ChoosePlace(placing: Placing) {
    val raff = LocalContext.current.raff
    val files = raff.files
    val myFiles = LocalAccount.current.folder
    val drives by files.drives.collectAsStateWithLifecycle()
    var loose by remember { mutableStateOf<PhotoFolder?>(null) }
    val close = { raff.placing.value = null }

    fun take(folder: PhotoFolder) {
        close()
        raff.life.launch { raff.photos.change { placing.choice.copy(folder = folder) } }
    }
    if (!placing.isElsewhere) {
        return PlaceDrawer(placing.choice.folder, myFiles, close, ::take) {
            raff.placing.value = placing.copy(isElsewhere = true)
        }
    }
    ChooseFolder(
        stringResource(R.string.photos_to),
        stringResource(R.string.upload_here),
        { raff.placing.value = placing.copy(isElsewhere = false) }
    ) { id, name ->
        val folder = PhotoFolder(id, name)
        if (id == myFiles || drives.any { it.folder == id }) loose = folder else take(folder)
    }
    loose?.let {
        Dialog(
            stringResource(R.string.photos_loose_title, it.name),
            { loose = null },
            stringResource(R.string.photos_loose, it.name),
            { take(it) },
            ButtonLook.Quiet,
            no = stringResource(R.string.photos_elsewhere)
        ) { Text(stringResource(R.string.photos_loose_text), color = Look.colours.mute, style = Look.body) }
    }
}

@Composable
private fun PlaceDrawer(
    now: PhotoFolder?,
    myFiles: String,
    onClose: () -> Unit,
    take: (PhotoFolder) -> Unit,
    goElsewhere: () -> Unit
) {
    val files = LocalContext.current.raff.files
    val usual = stringResource(R.string.photos_usual)
    val listing by remember { files.folder(myFiles) }.collectAsStateWithLifecycle(files.shown(myFiles))
    LaunchedEffect(Unit) { quietly { files.open(myFiles) } }
    val there = listing?.lines?.map { it.item }?.find { it.isFolder && it.name == usual }
    val doing = rememberDoing()
    Drawer(stringResource(R.string.photos_place), onClose) { close ->
        if (now != null) {
            Text(
                stringResource(R.string.photos_stays),
                Modifier.padding(horizontal = 20.dp).padding(bottom = 8.dp),
                Look.colours.mute,
                style = Look.body
            )
        }
        when {
            listing == null -> Skeleton { Column { RowBones(0) } }

            there == null -> DrawerItem(
                Icons.newFolder,
                stringResource(R.string.photos_create, usual),
                stringResource(R.string.photos_create_hint)
            ) {
                var made = ""
                if (!doing.isBusy) {
                    doing.start({ close { take(PhotoFolder(made, usual)) } }) { made = files.addFolder(myFiles, usual) }
                }
            }

            else -> DrawerItem(
                Icons.files,
                usual,
                stringResource(R.string.photos_there_hint),
                isChosen = there.id == now?.id
            ) { close { if (there.id != now?.id) take(PhotoFolder(there.id, usual)) } }
        }
        DrawerItem(
            Icons.move,
            stringResource(R.string.photos_elsewhere),
            stringResource(R.string.photos_elsewhere_hint)
        ) { close(goElsewhere) }
        Trouble(doing.trouble, Modifier.padding(horizontal = 20.dp))
    }
}
