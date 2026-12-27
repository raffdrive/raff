package app.raffdrive.files

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.activity.result.contract.ActivityResultContracts.TakePicture
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.NameDialog
import java.io.File
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.launch

/** The yellow button. Everything that can be put into this folder comes from here. */
@Composable
fun AddButton(folder: String, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val raff = context.raff
    val resources = LocalResources.current
    var isOpen by rememberSaveable { mutableStateOf(false) }
    var isNaming by rememberSaveable { mutableStateOf(false) }
    // The camera app can take so much memory that the phone closes us in the meantime.
    var photo by rememberSaveable { mutableStateOf<String?>(null) }

    val allowNotes = rememberLauncherForActivityResult(RequestPermission()) {}
    fun add(uris: List<Uri>) {
        if (uris.isEmpty()) return
        raff.life.launch { raff.uploads.add(folder, uris) }
        // So the phone can say how far it is while they use another app. It works without that too.
        if (Build.VERSION.SDK_INT >= 33) allowNotes.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    val files = rememberLauncherForActivityResult(OthersFiles(), ::add)
    val tree = rememberLauncherForActivityResult(OthersFolder()) { uri ->
        if (uri != null) raff.life.launch { raff.uploads.addTree(folder, uri) }
    }
    val camera = rememberLauncherForActivityResult(TakePicture()) { isTaken ->
        photo?.let(::File)?.takeIf { isTaken && it.length() > 0 }?.let { add(listOf(it.toUri())) }
        photo = null
    }
    fun open(launch: () -> Unit) = try {
        launch()
    } catch (_: ActivityNotFoundException) {
        raff.notices.tell(resources.getString(R.string.no_app))
    }

    Box(
        modifier.padding(16.dp).size(60.dp)
            .dropShadow(Look.add, Shadow(18.dp, Look.colours.shade.copy(alpha = 0.3f), offset = DpOffset(0.dp, 8.dp)))
            .clip(Look.add).background(Look.colours.gold).clickable(role = Role.Button) { isOpen = true },
        Alignment.Center
    ) {
        Icon(painterResource(Icons.add), stringResource(R.string.add_menu), Modifier.size(28.dp), Look.colours.goldInk)
    }

    if (isOpen) {
        Drawer(stringResource(R.string.add_menu), { isOpen = false }) { close ->
            DrawerItem(Icons.photos, stringResource(R.string.add_photos)) {
                close { open { files.launch(arrayOf("image/*", "video/*")) } }
            }
            DrawerItem(Icons.upload, stringResource(R.string.add_files)) {
                close { open { files.launch(arrayOf("*/*")) } }
            }
            DrawerItem(Icons.uploadFolder, stringResource(R.string.add_folder)) { close { open { tree.launch(null) } } }
            DrawerItem(Icons.camera, stringResource(R.string.add_camera)) {
                close {
                    open {
                        val (file, address) = forPhoto(context)
                        photo = file.path
                        camera.launch(address)
                    }
                }
            }
            DrawerItem(Icons.newFolder, stringResource(R.string.new_folder)) { close { isNaming = true } }
        }
    }
    if (isNaming) {
        NameDialog(stringResource(R.string.new_folder), stringResource(R.string.create), "", { isNaming = false }) {
            raff.files.addFolder(folder, it)
        }
    }
}

/** Where the camera app puts its photo, named like cameras do. */
private fun forPhoto(context: Context): Pair<File, Uri> {
    val now = DateTimeFormatter.ofPattern("yyyyMMdd_HHmmss").format(LocalDateTime.now())
    val file = context.raff.source.place("IMG_$now.jpg")
    return file to FileProvider.getUriForFile(context, "${context.packageName}.outbox", file)
}

/** Without our own files, which are in the list of the phone too. */
private fun Intent.withoutUs() = putExtra(DocumentsContract.EXTRA_EXCLUDE_SELF, true)

private class OthersFiles : OpenMultipleDocuments() {
    override fun createIntent(context: Context, input: Array<String>) = super.createIntent(context, input).withoutUs()
}

private class OthersFolder : OpenDocumentTree() {
    override fun createIntent(context: Context, input: Uri?) = super.createIntent(context, input).withoutUs()
}
