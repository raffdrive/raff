package app.raffdrive.admin

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Change
import app.raffdrive.api.models.Link
import app.raffdrive.api.models.NewPerson
import app.raffdrive.api.models.Person
import app.raffdrive.files.sendText
import app.raffdrive.login.LocalAccount
import app.raffdrive.net.json
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.CheckLine
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Field
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.Words
import app.raffdrive.ui.rememberDoing
import app.raffdrive.ui.rememberKeyboard
import java.time.Instant
import kotlinx.serialization.encodeToString

/** So many come at once. Whoever is not among them can be searched. */
const val MOST = 100

/** Something from the server that is still there after the phone was turned. A link comes only once. */
private inline fun <reified T : Any> asJson() =
    Saver<T?, String>({ it?.let { json.encodeToString(it) } }, { json.decodeFromString<T>(it) })

@Composable
fun People() {
    val raff = LocalContext.current.raff
    var isInviting by rememberSaveable { mutableStateOf(false) }
    var editing by rememberSaveable(stateSaver = asJson<Person>()) { mutableStateOf(null) }
    val find: (String) -> app.raffdrive.net.Answer<List<Person>> = raff.answers::people
    Searched(stringResource(R.string.people_search), stringResource(R.string.invite), { isInviting = true }, find, {
        stringResource(if (it == 0) R.string.people_none else R.string.people_more)
    }, { it.id }) { one ->
        val icon = if (one.isOff) {
            Icons.unshare
        } else if (one.isAdmin) {
            Icons.admin
        } else {
            Icons.person
        }
        MoreRow(icon, one.name, about(one), does = stringResource(R.string.change)) { editing = one }
    }
    if (isInviting) InviteDialog { isInviting = false }
    editing?.let { EditDialog(it) { editing = null } }
}

@Composable
private fun about(one: Person): String {
    val words = LocalWords.current
    fun Words.at(date: String) = short(Instant.parse(date).toEpochMilli())
    val invited = one.invitedUntil
    val seen = one.lastSeenAt
    val state = when {
        one.isOff -> stringResource(R.string.person_off)
        invited != null -> stringResource(R.string.person_invited, words.at(invited))
        seen != null -> stringResource(R.string.person_seen, words.at(seen))
        else -> stringResource(R.string.person_never)
    }
    return words.line(one.email, state)
}

@Composable
private fun InviteDialog(onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val name = rememberTextFieldState()
    val email = rememberTextFieldState()
    var isAdmin by rememberSaveable { mutableStateOf(false) }
    var made by rememberSaveable(stateSaver = asJson<Link>()) { mutableStateOf(null) }
    val doing = rememberDoing()
    made?.let { return LinkDialog(name.text.toString(), email.text.toString(), it, onClose) }
    val isFull = name.text.isNotBlank() && email.text.isNotBlank()
    Dialog(stringResource(R.string.invite_title), onClose, stringResource(R.string.invite), {
        doing.start {
            val new = NewPerson(email = email.text.toString(), isAdmin = isAdmin, name = name.text.toString())
            made = raff.login.api.patient().post("admin/people", new)
            raff.answers.reload("people")
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = isFull) {
        Field(stringResource(R.string.name), name, keyboard = rememberKeyboard(isName = true))
        Field(stringResource(R.string.email), email, keyboard = rememberKeyboard(KeyboardType.Email))
        CheckLine(stringResource(R.string.is_admin), stringResource(R.string.is_admin_hint), isAdmin) { isAdmin = it }
    }
}

@Composable
private fun EditDialog(one: Person, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val isMe = one.id == LocalAccount.current.id
    val name = rememberTextFieldState(one.name)
    val email = rememberTextFieldState(one.email)
    var isAdmin by rememberSaveable { mutableStateOf(one.isAdmin) }
    var isOff by rememberSaveable { mutableStateOf(one.isOff) }
    var made by rememberSaveable(stateSaver = asJson<Link>()) { mutableStateOf(null) }
    val doing = rememberDoing()
    val linking = rememberDoing()
    made?.let { return LinkDialog(one.name, one.email, it, onClose) }
    // Only what is different here. Another admin may have changed the rest in the meantime.
    val change = Change(
        email = email.text.toString().takeIf { it != one.email },
        isAdmin = isAdmin.takeIf { it != one.isAdmin },
        isOff = isOff.takeIf { it != one.isOff },
        name = name.text.toString().takeIf { it != one.name }
    )
    val isChanged = change != Change()
    Dialog(one.name, onClose, stringResource(R.string.save), {
        if (!isChanged) return@Dialog onClose()
        doing.start(onClose) {
            raff.login.api.put("admin/people/${one.id}", change)
            raff.answers.reload("people")
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = name.text.isNotBlank() && email.text.isNotBlank()) {
        Field(stringResource(R.string.name), name, keyboard = rememberKeyboard(isName = true))
        Field(stringResource(R.string.email), email, keyboard = rememberKeyboard(KeyboardType.Email))
        val hint = stringResource(if (isMe) R.string.not_yourself else R.string.is_admin_hint)
        CheckLine(stringResource(R.string.is_admin), hint, isAdmin, !isMe) { isAdmin = it }
        if (!isMe) {
            CheckLine(stringResource(R.string.is_off), stringResource(R.string.is_off_hint), isOff) { isOff = it }
        }
        if (!isMe && !one.isOff) {
            Text(
                stringResource(if (isChanged) R.string.link_new_save else R.string.link_new_text),
                Modifier.padding(top = 12.dp),
                Look.colours.mute,
                style = Look.small
            )
            Button(
                stringResource(R.string.link_new),
                Modifier.fillMaxWidth(),
                isBusy = linking.isBusy,
                isEnabled = !isChanged
            ) { linking.start { made = raff.login.api.patient().post("admin/people/${one.id}/link", Unit) } }
            Trouble(linking.trouble)
        }
    }
}

/** It works once, so whoever made it has to pass it on now. */
@Composable
private fun LinkDialog(name: String, email: String, made: Link, onClose: () -> Unit) {
    val context = LocalContext.current
    Dialog(
        stringResource(R.string.link),
        onClose,
        stringResource(R.string.send_link),
        { context.sendText(made.link) },
        no = stringResource(R.string.close)
    ) {
        val text = if (made.isMailed) {
            stringResource(R.string.link_mailed, email)
        } else {
            stringResource(R.string.link_text, name)
        }
        Text(text, color = Look.colours.mute, style = Look.body)
        made.trouble?.let { Trouble(stringResource(R.string.link_not_mailed, it)) }
        SelectionContainer {
            Column(Modifier.fillMaxWidth().background(Look.colours.panel, Look.control).padding(14.dp, 13.dp)) {
                Text(made.link, color = Look.colours.ink, style = Look.body)
            }
        }
        Button(stringResource(R.string.copy_link), Modifier.fillMaxWidth()) { context.raff.actions.copy(made.link) }
    }
}
