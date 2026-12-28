package app.raffdrive.photos

import android.annotation.SuppressLint
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.os.PowerManager
import android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS
import android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Mosaic
import app.raffdrive.uploads.FailedUploads
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Everything about photos that upload by themselves: whether, when, and which ones. */
@Composable
fun PhotoRows() {
    val context = LocalContext.current
    val resources = LocalResources.current
    val raff = context.raff
    val photos = raff.photos
    val known by photos.choice.collectAsStateWithLifecycle()
    val choice = known ?: return
    val state by photos.state.collectAsStateWithLifecycle(null)
    var maySee by remember { mutableStateOf(photos.maySee()) }
    LifecycleResumeEffect(Unit) {
        // Somebody may come back from the settings of the phone.
        maySee = photos.maySee()
        onPauseOrDispose {}
    }
    var isChoosing by rememberSaveable { mutableStateOf(false) }
    var isExplaining by rememberSaveable { mutableStateOf(false) }
    var showsFailed by rememberSaveable { mutableStateOf(false) }

    fun change(how: (PhotoChoice) -> PhotoChoice) {
        raff.life.launch { photos.change(how) }
    }
    val ask = rememberLauncherForActivityResult(RequestMultiplePermissions()) {
        maySee = photos.maySee()
        if (maySee) {
            change { it.copy(isOn = true) }
            isExplaining = context.mayStop()
        } else {
            raff.notices.tell(resources.getString(R.string.photos_not_allowed), resources.getString(R.string.allow)) {
                context.openSettings()
            }
        }
    }

    val now = state
    val hint = when {
        !choice.isOn -> stringResource(R.string.photos_hint)

        !maySee -> stringResource(R.string.photos_not_allowed)

        now == null -> ""

        else -> listOfNotNull(
            stringResource(R.string.photos_where),
            pluralStringResource(R.plurals.photos_done, now.done, now.done),
            now.waiting.takeIf { it > 0 }?.let {
                val isStopped = now.now.speed == null && choice.onlyWifi && context.isMetered()
                val text = if (isStopped) R.plurals.photos_waiting_wifi else R.plurals.photos_waiting
                pluralStringResource(text, it, it)
            }
        ).joinToString(", ")
    }
    MoreRow(Icons.photos, stringResource(R.string.photos_upload), hint, choice.isOn, choice.isOn && !maySee) {
        if (choice.isOn && maySee) change { it.copy(isOn = false) } else ask.launch(AutoUpload.needed.toTypedArray())
    }
    if (isExplaining) {
        Dialog(
            stringResource(R.string.photos_background_title),
            { isExplaining = false },
            stringResource(R.string.go_on),
            {
                isExplaining = false
                context.askToRunInBackground()
            },
            no = stringResource(R.string.not_now)
        ) { Text(stringResource(R.string.photos_background_text), color = Look.colours.mute, style = Look.body) }
    }
    if (!choice.isOn) return
    if (now != null && now.waiting > 0) {
        Mosaic(Modifier.fillMaxWidth().padding(start = 72.dp, end = 16.dp, top = 10.dp, bottom = 10.dp)) {
            now.now.part
        }
    }
    if (now != null && now.now.failed > 0) {
        val failed = pluralStringResource(R.plurals.upload_failed, now.now.failed, now.now.failed)
        MoreRow(Icons.failed, failed, stringResource(R.string.photos_failed_hint), isTrouble = true) {
            showsFailed = true
        }
    }
    MoreRow(
        Icons.wifi,
        stringResource(R.string.photos_wifi),
        stringResource(R.string.photos_wifi_hint),
        choice.onlyWifi
    ) {
        change { it.copy(onlyWifi = !it.onlyWifi) }
    }
    if (!maySee) return
    val albums by produceState<List<Album>?>(null, now?.done) {
        value = withContext(Dispatchers.IO) { photos.albums() }
    }
    val chosen = albums?.filter { it.isChosen(choice) }
    MoreRow(
        Icons.albums,
        stringResource(R.string.photos_albums),
        chosen?.map { it.name.ifBlank { stringResource(R.string.photos_no_name) } }?.joinToString(", ") ?: ""
    ) {
        isChoosing = true
    }

    albums?.takeIf { isChoosing }?.let { all ->
        ChooseAlbums(all, choice) { ids ->
            isChoosing = false
            if (ids != null) change { it.copy(albums = ids) }
        }
    }
    if (showsFailed && now != null) FailedUploads(photos.uploads, now.now) { showsFailed = false }
}

private fun Album.isChosen(choice: PhotoChoice) = choice.albums?.contains(id) ?: isCamera

@Composable
private fun ChooseAlbums(all: List<Album>, choice: PhotoChoice, onClose: (Set<String>?) -> Unit) {
    val before = remember { all.filter { it.isChosen(choice) }.map(Album::id).toSet() }
    var chosen by rememberSaveable { mutableStateOf(before.toList()) }
    Drawer(stringResource(R.string.photos_albums), { onClose(chosen.toSet().takeIf { it != before }) }) {
        for (album in all) {
            val isOn = album.id in chosen
            Row(
                Modifier.fillMaxWidth().toggleable(isOn, role = Role.Checkbox) {
                    chosen = if (it) chosen + album.id else chosen - album.id
                }.heightIn(min = 60.dp).padding(horizontal = 20.dp, vertical = 6.dp),
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically
            ) {
                AsyncImage(
                    album.cover,
                    null,
                    Modifier.size(44.dp).clip(Look.icon).background(Look.colours.line),
                    contentScale = ContentScale.Crop
                )
                Column(Modifier.weight(1f)) {
                    Text(
                        album.name.ifBlank {
                            stringResource(R.string.photos_no_name)
                        },
                        color = Look.colours.ink,
                        style = Look.name
                    )
                    Text(
                        pluralStringResource(R.plurals.photos_count, album.count, album.count),
                        color = Look.colours.mute,
                        style = Look.small
                    )
                }
                Tick(isOn)
            }
        }
    }
}

/** The box of a line of which several can be chosen. */
@Composable
private fun Tick(isOn: Boolean) {
    val edge = if (isOn) Look.colours.accent else Look.colours.field
    val back = if (isOn) Look.colours.accent else Color.Transparent
    Box(Modifier.size(22.dp).background(back, Look.icon).border(2.dp, edge, Look.icon), Alignment.Center) {
        if (isOn) Icon(painterResource(Icons.check), null, Modifier.size(16.dp), Look.colours.paper)
    }
}

private fun Context.isMetered() = getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

private fun Context.openSettings() =
    startActivity(Intent(ACTION_APPLICATION_DETAILS_SETTINGS, "package:$packageName".toUri()))

/** Many phones close an app after a few days, unless somebody allows it to go on. */
private fun Context.mayStop() =
    !getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

/** Without this many phones close the app after a few days, and then no photo goes any more. */
@SuppressLint("BatteryLife") // photos that upload by themselves are what this is for
private fun Context.askToRunInBackground() {
    try {
        startActivity(Intent(ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, "package:$packageName".toUri()))
    } catch (_: ActivityNotFoundException) {
        // A few phones have no such page. Then it depends on how often somebody opens the app.
    }
}
