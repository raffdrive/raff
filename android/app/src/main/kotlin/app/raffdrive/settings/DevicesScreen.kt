package app.raffdrive.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
import app.raffdrive.R
import app.raffdrive.api.models.Device
import app.raffdrive.files.Again
import app.raffdrive.files.Confirm
import app.raffdrive.files.RowBones
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.readable
import java.time.Instant

/** Where this person is logged in. A new login leads here too, so they can end it. */
@Composable
fun DevicesScreen(back: () -> Unit) {
    val raff = LocalContext.current.raff
    val answer = remember { raff.answers.devices() }
    var ending by remember { mutableStateOf<Device?>(null) }
    var isEndingOthers by remember { mutableStateOf(false) }
    LaunchedEffect(answer) { answer.load() }
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.devices), back)
        val devices = answer.now
        if (devices == null) {
            if (answer.trouble != null) Again(answer) else Skeleton { Column { repeat(3) { RowBones(it) } } }
        } else {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
                item {
                    Text(
                        stringResource(R.string.devices_text),
                        Modifier.readable().fillMaxWidth().padding(16.dp, 12.dp, 16.dp, 8.dp),
                        Look.colours.mute,
                        style = Look.small
                    )
                }
                items(devices.sortedByDescending { it.current }, { it.id }) { one ->
                    Column(Modifier.animateItem().readable()) { DeviceRow(one) { ending = one } }
                }
                if (devices.size > 2) {
                    item {
                        Button(
                            stringResource(R.string.log_out_others),
                            Modifier.padding(horizontal = 8.dp),
                            ButtonLook.PlainDanger
                        ) { isEndingOthers = true }
                    }
                }
            }
        }
    }
    val yes = stringResource(R.string.log_out)
    ending?.let { one ->
        // A program does not log in again, it is out for good.
        val title = if (one.isProgram) R.string.program_remove_title else R.string.log_out_device_title
        val text = if (one.isProgram) R.string.program_remove_text else R.string.log_out_device_text
        val word = if (one.isProgram) stringResource(R.string.remove) else yes
        Confirm(stringResource(title, one.name), stringResource(text), word, { ending = null }) {
            raff.login.api.delete<Unit>("devices/${one.id}")
            answer.load()
        }
    }
    if (isEndingOthers) {
        val text = stringResource(R.string.log_out_others_text)
        Confirm(stringResource(R.string.log_out_others_title), text, yes, { isEndingOthers = false }) {
            raff.login.api.delete<Unit>("devices")
            answer.load()
        }
    }
}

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
