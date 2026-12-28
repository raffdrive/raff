package app.raffdrive.admin

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.ChangeDrive
import app.raffdrive.api.models.DriveDetails
import app.raffdrive.api.models.KeepThis
import app.raffdrive.api.models.NewDrive
import app.raffdrive.api.models.NewKeep
import app.raffdrive.api.models.SharedDrive
import app.raffdrive.files.Confirm
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Field
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.rememberDoing
import app.raffdrive.ui.rememberKeyboard
import java.math.BigDecimal

private enum class DriveWish { Menu, Change, Hold, Release, Remove }

@Composable
fun Drives(open: (Place) -> Unit) {
    val raff = LocalContext.current.raff
    var isAdding by rememberSaveable { mutableStateOf(false) }
    var chosen by remember { mutableStateOf<Pair<DriveDetails, DriveWish>?>(null) }
    val find: (String) -> app.raffdrive.net.Answer<List<DriveDetails>> = raff.answers::allDrives
    val words = LocalWords.current
    Searched(stringResource(R.string.drive_search), stringResource(R.string.drive_add), { isAdding = true }, find, {
        stringResource(if (it == 0) R.string.drive_none else R.string.drive_more)
    }, { it.id }) { one ->
        val used = words.size(one.usedBytes)
        val text = one.limitBytes?.let { stringResource(R.string.used_of, used, words.size(it)) }
            ?: stringResource(R.string.used_only, used)
        val icon = if (one.isShared) Icons.drive else Icons.person
        val about = words.line(text, stringResource(R.string.holds).takeIf { one.hold != null })
        MoreRow(icon, one.name, about, does = stringResource(R.string.change)) { chosen = one to DriveWish.Menu }
    }
    val close = { chosen = null }
    // Nobody can open a new one yet, so the next question is: who?
    if (isAdding) DriveDialog(null, { isAdding = false }) { folder, name -> open(Place.DrivePeople(folder, name)) }
    val (drive, wish) = chosen ?: return
    when (wish) {
        DriveWish.Menu -> Drawer(drive.name, close) { slide ->
            if (drive.isShared) {
                DrawerItem(Icons.shared, stringResource(R.string.people)) {
                    slide { open(Place.DrivePeople(drive.folder, drive.name)) }
                }
            }
            val text = if (drive.isShared) R.string.drive_change else R.string.drive_limit_change
            DrawerItem(Icons.rename, stringResource(text)) { slide { chosen = drive to DriveWish.Change } }
            val hold = if (drive.hold == null) {
                R.string.hold_add to DriveWish.Hold
            } else {
                R.string.hold_remove to DriveWish.Release
            }
            DrawerItem(Icons.hold, stringResource(hold.first)) { slide { chosen = drive to hold.second } }
            if (drive.isShared) {
                DrawerItem(Icons.bin, stringResource(R.string.drive_remove), isDanger = true) {
                    slide { chosen = drive to DriveWish.Remove }
                }
            }
        }

        DriveWish.Change -> DriveDialog(drive, close) { _, _ -> }

        DriveWish.Hold -> HoldDialog(drive, close)

        DriveWish.Release -> Confirm(
            stringResource(R.string.hold_remove_title, drive.name),
            stringResource(R.string.hold_remove_text),
            stringResource(R.string.hold_remove),
            close
        ) {
            raff.login.api.delete<Unit>("admin/keeps/${drive.hold}")
            raff.answers.reload("drives")
            raff.answers.holds().load()
        }

        DriveWish.Remove -> Confirm(
            stringResource(R.string.remove_title, drive.name),
            stringResource(R.string.drive_remove_text),
            stringResource(R.string.drive_remove),
            close
        ) {
            raff.login.api.delete<Unit>("admin/drives/${drive.id}")
            raff.answers.reload("drives")
        }
    }
}

/** A new shared drive, or one that is there. */
@Composable
private fun DriveDialog(drive: DriveDetails?, onClose: () -> Unit, onMade: (folder: String, name: String) -> Unit) {
    val raff = LocalContext.current.raff
    val name = rememberTextFieldState(drive?.name.orEmpty())
    val limit = rememberTextFieldState(inGb(drive?.limitBytes))
    var made by remember { mutableStateOf<NewDrive?>(null) }
    val doing = rememberDoing()
    val yes = stringResource(if (drive == null) R.string.add else R.string.save)
    Dialog(drive?.name ?: stringResource(R.string.drive_add), onClose, yes, {
        val typed = name.text.toString()
        val done = {
            onClose()
            made?.let { onMade(it.folder, typed) }
            Unit
        }
        doing.start(done) {
            val api = raff.login.api
            if (drive == null) {
                made = api.post("admin/drives", SharedDrive(typed, limit.bytes()))
            } else {
                val change = ChangeDrive(limit.bytes(), typed.takeIf { drive.isShared })
                api.put("admin/drives/${drive.id}", change)
            }
            raff.answers.reload("drives")
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = name.text.isNotBlank() && limit.isLimit()) {
        if (drive == null) Text(stringResource(R.string.drives_text), color = Look.colours.mute, style = Look.body)
        if (drive?.isShared != false) {
            Field(stringResource(R.string.name), name, keyboard = rememberKeyboard(isName = true))
        }
        LimitField(limit, stringResource(R.string.drive_limit), stringResource(R.string.drive_limit_hint))
    }
}

@Composable
private fun HoldDialog(drive: DriveDetails, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val reason = rememberTextFieldState()
    val doing = rememberDoing()
    val title = stringResource(R.string.hold_add)
    Dialog(title, onClose, title, {
        doing.start(onClose) {
            raff.login.api.post<NewKeep, KeepThis>("admin/keeps", KeepThis(drive.folder, reason.text.toString()))
            raff.answers.reload("drives")
            raff.answers.holds().load()
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = reason.text.isNotBlank()) {
        Text(stringResource(R.string.hold_add_text, drive.name), color = Look.colours.mute, style = Look.body)
        Field(stringResource(R.string.hold_reason), reason, keyboard = rememberKeyboard(isName = true))
    }
}

/** A limit in GB. Empty means none. */
@Composable
fun LimitField(text: TextFieldState, name: String, hint: String) =
    Field(name, text, hint = hint, keyboard = rememberKeyboard(KeyboardType.Decimal))

fun inGb(bytes: Long?): String =
    bytes?.let { BigDecimal(it).movePointLeft(9).stripTrailingZeros().toPlainString() }.orEmpty()

/** Many keyboards have a comma instead of a point. */
private fun TextFieldState.gb() = text.trim().replace(Regex("[,٫]"), ".").toBigDecimalOrNull()

fun TextFieldState.isLimit() = text.isBlank() || gb()?.let { it.signum() > 0 } == true

fun TextFieldState.bytes(): Long? = gb()?.takeIf { it.signum() > 0 }?.movePointRight(9)?.toLong()
