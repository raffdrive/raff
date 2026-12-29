package app.raffdrive.settings

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.BuildConfig
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Device
import app.raffdrive.files.Again
import app.raffdrive.files.Confirm
import app.raffdrive.files.RowBones
import app.raffdrive.files.Section
import app.raffdrive.login.Who
import app.raffdrive.news.PushRow
import app.raffdrive.raff
import app.raffdrive.ui.Badge
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Choices
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Hue
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Theme
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.readable
import java.time.Instant
import java.util.Locale
import kotlinx.coroutines.launch

/** Who is logged in and where, and how this app looks. Everything else about an account is on the website. */
@Composable
fun SettingsScreen(who: Who.Somebody, showsDevices: Boolean, open: (Place) -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    val raff = context.raff
    val drives by raff.files.drives.collectAsStateWithLifecycle()
    val account = who.account
    val inset = Modifier.padding(horizontal = 16.dp)
    var isLeaving by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.settings), back)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().readable()) {
            IconRow({ Badge(account.name, Modifier.size(42.dp)) }, account.name, hint = account.email)
            drives.find { it.isMine }?.let { drive ->
                val words = LocalWords.current
                val used = words.size(drive.usedBytes)
                val text = drive.limitBytes?.let { stringResource(R.string.used_of, used, words.size(it)) }
                    ?: stringResource(R.string.used_only, used)
                MoreRow(Icons.drive, stringResource(R.string.storage), text, does = stringResource(R.string.show)) {
                    open(Place.Storage)
                }
            }
            val server = account.address.removePrefix("https://").trimEnd('/')
            MoreRow(
                Icons.website,
                stringResource(R.string.on_the_website),
                server,
                does = stringResource(R.string.change)
            ) {
                context.browse("${account.address}settings", raff.notices::tell)
            }
            MoreRow(Icons.logOut, stringResource(R.string.log_out)) { isLeaving = true }

            Section(stringResource(R.string.this_app), inset)
            Looks()
            Hues()
            LanguageRow()
            LockRow()

            Section(stringResource(R.string.news), inset)
            PushRow()

            // A new login leads here, to the list where they can end it.
            val devices = remember { BringIntoViewRequester() }
            if (showsDevices) {
                val list = raff.answers.devices()
                LaunchedEffect(list.now == null) { devices.bringIntoView() }
            }
            Column(Modifier.bringIntoViewRequester(devices)) {
                Section(stringResource(R.string.devices), inset)
                Text(
                    stringResource(R.string.devices_text),
                    Modifier.padding(16.dp, 0.dp, 16.dp, 8.dp),
                    Look.colours.mute,
                    style = Look.small
                )
                Devices()
            }

            Text(
                "Raff ${BuildConfig.VERSION_NAME}",
                Modifier.padding(16.dp, 24.dp),
                Look.colours.mute,
                style = Look.small
            )
        }
    }
    if (isLeaving) {
        val uploads by raff.uploads.now.collectAsStateWithLifecycle()
        val waiting = (uploads.all - uploads.finished + uploads.failed).takeIf { it > 0 }
        val lost = waiting?.let { " " + pluralStringResource(R.plurals.log_out_uploads, it, it) }.orEmpty()
        Confirm(
            stringResource(R.string.log_out_title),
            stringResource(R.string.log_out_text) + lost,
            stringResource(R.string.log_out),
            { isLeaving = false }
        ) { raff.life.launch { raff.login.logOut() }.join() }
    }
}

/** Shows it in the browser of the phone. */
fun Context.browse(address: String, tell: (String) -> Unit) = try {
    startActivity(Intent(Intent.ACTION_VIEW, address.toUri()))
} catch (_: ActivityNotFoundException) {
    tell(getString(R.string.login_no_browser))
}

/** Android has its own list of languages for every app. Older phones speak the same one everywhere. */
@Composable
private fun LanguageRow() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val context = LocalContext.current
    val now = stringResource(R.string.language)
    val name =
        remember(now) {
            Locale.forLanguageTag(now).run { getDisplayName(this).replaceFirstChar { it.titlecase(this) } }
        }
    MoreRow(Icons.languages, stringResource(R.string.languages), name, does = stringResource(R.string.change)) {
        val app = "package:${context.packageName}".toUri()
        runCatching { context.startActivity(Intent(Settings.ACTION_APP_LOCALE_SETTINGS, app)) }
    }
}

@Composable
private fun Looks() {
    val store = LocalContext.current.raff.choices
    val now by store.now.collectAsStateWithLifecycle()
    var isOpen by rememberSaveable { mutableStateOf(false) }
    val names = mapOf(
        Theme.System to (Icons.phoneLook to R.string.theme_system),
        Theme.Light to (Icons.light to R.string.theme_light),
        Theme.Dark to (Icons.dark to R.string.theme_dark)
    )
    val theme = (now ?: Choices()).theme
    val (icon, name) = names.getValue(theme)
    MoreRow(icon, stringResource(R.string.theme), stringResource(name), does = stringResource(R.string.change)) {
        isOpen =
            true
    }
    if (!isOpen) return
    Drawer(stringResource(R.string.theme), { isOpen = false }) { close ->
        for ((one, says) in names) {
            DrawerItem(says.first, stringResource(says.second), isChosen = one == theme) {
                close { store.change { it.copy(theme = one) } }
            }
        }
    }
}

@Composable
private fun Hues() {
    val store = LocalContext.current.raff.choices
    val now by store.now.collectAsStateWithLifecycle()
    var isOpen by rememberSaveable { mutableStateOf(false) }
    val names = mapOf(
        Hue.Blue to R.string.hue_blue,
        Hue.Green to R.string.hue_green,
        Hue.Purple to R.string.hue_purple,
        Hue.Brown to R.string.hue_brown,
        Hue.Grey to R.string.hue_grey
    )
    val hue = (now ?: Choices()).hue
    val title = stringResource(R.string.hue)
    MoreRow(Icons.colour, title, stringResource(names.getValue(hue)), does = stringResource(R.string.change)) {
        isOpen = true
    }
    if (!isOpen) return
    Drawer(title, { isOpen = false }) { close ->
        for ((one, says) in names) {
            val shows = if (Look.colours.isDark) one.dark else one.light
            DrawerItem(
                { Box(Modifier.size(22.dp).background(shows.button, CircleShape)) },
                stringResource(says),
                isChosen = one == hue
            ) { close { store.change { it.copy(hue = one) } } }
        }
    }
}

@Composable
private fun LockRow() {
    val raff = LocalContext.current.raff
    val now by raff.choices.now.collectAsStateWithLifecycle()
    val isOn = now?.isLocked == true
    // Turning it on or off needs the same as getting in.
    val ask = rememberLauncherForActivityResult(StartActivityForResult()) {
        if (it.resultCode != android.app.Activity.RESULT_OK) return@rememberLauncherForActivityResult
        raff.lock.isOpen = true
        raff.choices.change { choices -> choices.copy(isLocked = !choices.isLocked) }
    }
    val none = stringResource(R.string.lock_none)
    MoreRow(Icons.fingerprint, stringResource(R.string.lock), stringResource(R.string.lock_hint), isOn) {
        val question = raff.lock.question()
        when {
            question != null -> ask.launch(question)
            isOn -> raff.choices.change { it.copy(isLocked = false) }
            else -> raff.notices.tell(none)
        }
    }
}

@Composable
private fun Devices() {
    val raff = LocalContext.current.raff
    val answer = remember { raff.answers.devices() }
    var ending by remember { mutableStateOf<Device?>(null) }
    var isEndingOthers by remember { mutableStateOf(false) }
    LaunchedEffect(answer) { answer.load() }
    val devices = answer.now ?: return if (answer.trouble != null) {
        Again(answer)
    } else {
        Skeleton { Column { repeat(2) { RowBones(it) } } }
    }
    // Every login of a test is one, for example. So many lines would keep the screen busy for seconds.
    var showsAll by rememberSaveable { mutableStateOf(false) }
    val sorted = devices.sortedByDescending { it.current }
    for (one in if (showsAll) sorted else sorted.take(FEW)) DeviceRow(one) { ending = one }
    if (!showsAll && sorted.size > FEW) {
        Button(
            stringResource(R.string.show_all, sorted.size),
            Modifier.padding(horizontal = 8.dp),
            ButtonLook.Plain
        ) { showsAll = true }
    }
    if (devices.size > 2) {
        Button(
            stringResource(R.string.log_out_others),
            Modifier.padding(horizontal = 8.dp),
            ButtonLook.PlainDanger
        ) { isEndingOthers = true }
    }
    val text = stringResource(R.string.log_out_device_text)
    val othersText = stringResource(R.string.log_out_others_text)
    val yes = stringResource(R.string.log_out)
    ending?.let { one ->
        // A program does not log in again, it is out for good.
        val title = if (one.isProgram) R.string.program_remove_title else R.string.log_out_device_title
        val more = if (one.isProgram) stringResource(R.string.program_remove_text) else text
        val word = if (one.isProgram) stringResource(R.string.remove) else yes
        Confirm(stringResource(title, one.name), more, word, { ending = null }) {
            raff.login.api.delete<Unit>("devices/${one.id}")
            answer.load()
        }
    }
    if (isEndingOthers) {
        Confirm(stringResource(R.string.log_out_others_title), othersText, yes, { isEndingOthers = false }) {
            raff.login.api.delete<Unit>("devices")
            answer.load()
        }
    }
}

private const val FEW = 10

/** Something that opens the files as a network drive. */
private val Device.isProgram get() = kind == "webdav"

@Composable
private fun DeviceRow(one: Device, end: () -> Unit) {
    val isPhone = remember(one.name) { Regex("Android|iPhone|iPad").containsMatchIn(one.name) || one.kind == "android" }
    val words = LocalWords.current
    val used = words.short(Instant.parse(one.lastUsedAt).toEpochMilli())
    val about = when {
        one.current -> words.line(stringResource(R.string.this_device), one.lastIp)

        // Until then the address is the one of the browser that made the password.
        one.isProgram && one.lastUsedAt == one.createdAt -> stringResource(R.string.program_unused)

        else -> words.line(stringResource(R.string.used, used), one.lastIp)
    }
    val icon = if (one.isProgram) {
        Icons.network
    } else if (isPhone) {
        Icons.kept
    } else {
        Icons.computer
    }
    IconRow({ LineIcon(icon) }, one.name, hint = about) {
        if (!one.current) {
            val word = if (one.isProgram) R.string.remove else R.string.log_out
            Button(stringResource(word), look = ButtonLook.Plain, onClick = end)
        }
    }
}
