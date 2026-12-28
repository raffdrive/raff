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
import androidx.compose.foundation.clickable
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
import androidx.compose.runtime.MutableState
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.going.Going
import app.raffdrive.going.more
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.readable
import app.raffdrive.uploads.title
import kotlinx.coroutines.launch

/** In the list of all places it is one line: how it is right now. Everything about it is on its own page. */
@Composable
fun PhotoLine(open: () -> Unit) {
    val photos = LocalContext.current.raff.photos
    val known by photos.choice.collectAsStateWithLifecycle()
    val state by photos.state.collectAsStateWithLifecycle(null)
    val held by photos.held.collectAsStateWithLifecycle(null)
    val maySee by rememberMaySee()
    val choice = known ?: return
    val now = state
    val failed = now?.now?.failed ?: 0
    val trouble = when {
        !choice.isOn -> null
        !maySee -> stringResource(R.string.photos_not_allowed)
        choice.folder == null -> stringResource(R.string.photos_need_folder)
        held != null -> stringResource(R.string.photos_held_title)
        failed > 0 -> pluralStringResource(R.plurals.upload_failed, failed, failed)
        else -> null
    }
    val hint = trouble ?: when {
        !choice.isOn -> stringResource(R.string.photos_off)
        now == null -> ""
        now.waiting > 0 -> LocalResources.current.title(now.now)
        else -> stringResource(R.string.photos_all_done)
    }
    val isGoing = choice.isOn && now != null && now.waiting > 0
    MoreRow(
        Icons.photos,
        stringResource(R.string.photos),
        hint,
        isTrouble = trouble != null,
        hasEnd = !isGoing,
        open = open
    )
    if (isGoing) HowFar(now.now, open)
}

/** How much, how fast and how long, below the line it belongs to. */
@Composable
private fun HowFar(now: Going, open: () -> Unit) {
    val press = Modifier.clickable(role = Role.Button, onClick = open)
    Column(press.padding(start = 72.dp, end = 16.dp, top = 2.dp, bottom = 12.dp)) {
        val far = LocalResources.current.more(now, LocalWords.current)
        Text(far, color = Look.colours.mute, style = Look.small)
        Mosaic(Modifier.fillMaxWidth().padding(top = 8.dp)) { now.part }
    }
    HorizontalDivider(Modifier.padding(start = 72.dp), color = Look.colours.line)
}

/** Somebody may come back from the settings of the phone. */
@Composable
private fun rememberMaySee(): MutableState<Boolean> {
    val photos = LocalContext.current.raff.photos
    val maySee = remember { mutableStateOf(photos.maySee()) }
    LifecycleResumeEffect(Unit) {
        maySee.value = photos.maySee()
        onPauseOrDispose {}
    }
    return maySee
}

@Composable
fun PhotoScreen(back: () -> Unit) = Column(Modifier.fillMaxSize()) {
    TopBar(stringResource(R.string.photos), back)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().readable()) {
        PhotoRows()
    }
}

/** Everything about photos that upload by themselves: whether, when, where to, and which ones. */
@Composable
private fun PhotoRows() {
    val context = LocalContext.current
    val resources = LocalResources.current
    val raff = context.raff
    val photos = raff.photos
    val known by photos.choice.collectAsStateWithLifecycle()
    val choice = known ?: return
    val state by photos.state.collectAsStateWithLifecycle(null)
    var maySee by rememberMaySee()
    var isChoosing by rememberSaveable { mutableStateOf(false) }
    var isStarting by rememberSaveable { mutableStateOf(false) }
    var asksWhy by rememberSaveable { mutableStateOf(false) }
    val held by photos.held.collectAsStateWithLifecycle(null)
    var isExplaining by rememberSaveable { mutableStateOf(false) }
    var isStopping by rememberSaveable { mutableStateOf(false) }

    fun change(how: (PhotoChoice) -> PhotoChoice) {
        raff.life.launch { photos.change(how) }
    }
    val ask = rememberLauncherForActivityResult(RequestMultiplePermissions()) {
        maySee = photos.maySee()
        if (maySee) {
            if (choice.isOn) raff.life.launch { photos.look() } else isStarting = true
        } else {
            raff.notices.tell(resources.getString(R.string.photos_not_allowed), resources.getString(R.string.allow)) {
                context.openSettings()
            }
        }
    }

    val now = state
    val folder = choice.folder
    // Somebody can give it another name.
    val place by produceState(folder?.name ?: "", folder) {
        if (folder != null) raff.files.item(folder.id).collect { value = it?.name ?: folder.name }
    }
    val hint = when {
        !choice.isOn -> stringResource(R.string.photos_hint)

        !maySee -> stringResource(R.string.photos_not_allowed)

        folder == null -> stringResource(R.string.photos_need_folder)

        now == null -> ""

        else -> {
            val done = pluralStringResource(R.plurals.photos_done, now.done, now.done)
            val waiting = now.waiting.takeIf { it > 0 }?.let {
                val isStopped = now.now.speed == null && choice.onlyWifi && context.isMetered()
                val text = if (isStopped) R.plurals.photos_waiting_wifi else R.plurals.photos_waiting
                pluralStringResource(text, it, it)
            }
            LocalWords.current.line(listOfNotNull(done, waiting), ", ")
        }
    }
    val isGoing = choice.isOn && now != null && now.waiting > 0
    val showAll = { raff.showsPhotos.value = true }
    val begin = { ask.launch(AutoUpload.needed.toTypedArray()) }
    MoreRow(
        Icons.photos,
        stringResource(R.string.photos_upload),
        hint,
        choice.isOn,
        choice.isOn && (!maySee || folder == null),
        hasEnd = !isGoing,
        turn = { if (choice.isOn) isStopping = true else begin() },
        open = {
            when {
                !choice.isOn || !maySee -> begin()
                folder == null -> raff.placing.value = Placing(choice)
                else -> showAll()
            }
        }
    )
    if (isGoing) HowFar(now.now, showAll)
    if (isStopping) {
        StopDialog(now?.waiting ?: 0, { isStopping = false }) { change { it.copy(isOn = false) } }
    }
    var wasOn by remember { mutableStateOf(choice.isOn) }
    LaunchedEffect(choice.isOn) {
        if (choice.isOn && !wasOn) isExplaining = context.mayStop()
        wasOn = choice.isOn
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
    val albums by produceState<List<Album>?>(null, now?.done, isStarting, maySee, choice.isOn) {
        if (maySee && (choice.isOn || isStarting)) value = photos.albums()
    }
    albums?.takeIf { isStarting }?.let { all ->
        StartDrawer(all, choice, { isStarting = false }) { ids ->
            val next = choice.copy(isOn = true, albums = ids)
            if (folder == null) raff.placing.value = Placing(next) else change { next }
        }
    }
    if (!choice.isOn) return
    held?.let {
        val waited = pluralStringResource(R.plurals.photos_held, it.count, it.count)
        MoreRow(Icons.failed, stringResource(R.string.photos_held_title), waited, isTrouble = true) { asksWhy = true }
        if (asksWhy) HeldDialog(it) { asksWhy = false }
    }
    if (now != null && now.now.failed > 0) {
        val failed = pluralStringResource(R.plurals.upload_failed, now.now.failed, now.now.failed)
        MoreRow(Icons.failed, failed, stringResource(R.string.photos_failed_hint), isTrouble = true, open = showAll)
    }
    MoreRow(
        Icons.wifi,
        stringResource(R.string.photos_wifi),
        stringResource(R.string.photos_wifi_hint),
        choice.onlyWifi
    ) {
        change { it.copy(onlyWifi = !it.onlyWifi) }
    }
    if (folder != null) {
        MoreRow(Icons.files, stringResource(R.string.photos_folder), place) { raff.placing.value = Placing(choice) }
    }
    if (!maySee) return
    val chosen = albums?.filter { it.isChosen(choice) }
    MoreRow(
        Icons.albums,
        stringResource(R.string.photos_albums),
        LocalWords.current.line(
            chosen.orEmpty().map { it.name.ifBlank { stringResource(R.string.photos_no_name) } },
            ", "
        )
    ) {
        isChoosing = true
    }

    albums?.takeIf { isChoosing }?.let { all ->
        ChooseAlbums(all, choice) { ids ->
            isChoosing = false
            if (ids != null) change { it.copy(albums = ids) }
        }
    }
}

private fun Context.isMetered() = getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

internal fun Context.openSettings() =
    startActivity(Intent(ACTION_APPLICATION_DETAILS_SETTINGS, "package:$packageName".toUri()))

/** Many phones close an app after a few days, unless somebody allows it to go on. */
internal fun Context.mayStop() =
    !getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

/** Without this many phones close the app after a few days, and then no photo goes any more. */
@SuppressLint("BatteryLife") // photos that upload by themselves are what this is for
internal fun Context.askToRunInBackground() {
    try {
        startActivity(Intent(ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, "package:$packageName".toUri()))
    } catch (_: ActivityNotFoundException) {
        // A few phones have no such page. Then it depends on how often somebody opens the app.
    }
}
