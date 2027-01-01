package app.raffdrive.admin

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.MailServer
import app.raffdrive.api.models.Only
import app.raffdrive.api.models.SaveSso
import app.raffdrive.api.models.Security
import app.raffdrive.api.models.SsoDetails
import app.raffdrive.files.Confirm
import app.raffdrive.login.LocalAccount
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.CheckLine
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Field
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.OneOf
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import app.raffdrive.ui.rememberKeyboard

@Composable
fun SsoPart(address: String) {
    val raff = LocalContext.current.raff
    val sso = raff.answers.sso()
    var editing by remember { mutableStateOf<SsoDetails?>(null) }
    var isAdding by rememberSaveable { mutableStateOf(false) }
    var isAsking by rememberSaveable { mutableStateOf(false) }
    val doing = rememberDoing()
    val fixed = stringResource(R.string.is_fixed)
    val change = stringResource(R.string.change)

    suspend fun only(isOn: Boolean) {
        raff.login.api.put("admin/sso/only", Only(isOn))
        sso.load()
    }
    Part(R.string.sso)
    val words = LocalWords.current
    Loaded(sso, 2) { now ->
        for (one in now.all) {
            val used = if (one.isOn) {
                stringResource(R.string.sso_people, one.people)
            } else {
                stringResource(R.string.person_off)
            }
            if (one.id == now.fixed) {
                IconRow({ LineIcon(Icons.sso) }, one.name, hint = words.line(one.issuer, fixed, used))
            } else {
                MoreRow(Icons.sso, one.name, words.line(one.issuer, used), does = change) { editing = one }
            }
        }
        if (now.all.isNotEmpty() || now.only) {
            val name = stringResource(R.string.only_sso)
            val state = stringResource(if (now.only) R.string.only_sso_on else R.string.only_sso_off)
            if (now.onlyIsFixed) {
                IconRow({ LineIcon(Icons.clean) }, name, hint = words.line(state, fixed))
            } else {
                MoreRow(Icons.clean, name, state, now.only) {
                    if (now.only) doing.start { only(false) } else isAsking = true
                }
            }
        }
        Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
        Button(stringResource(R.string.sso_add), Modifier.padding(4.dp), ButtonLook.Plain) { isAdding = true }
    }
    if (isAdding) SsoDialog(null, address) { isAdding = false }
    editing?.let { SsoDialog(it, address) { editing = null } }
    if (isAsking) {
        Confirm(
            stringResource(R.string.only_sso_title),
            "${stringResource(R.string.only_sso_text)} ${stringResource(R.string.only_sso_without)}",
            stringResource(R.string.switch_on),
            { isAsking = false }
        ) { only(true) }
    }
}

@Composable
private fun SsoDialog(old: SsoDetails?, address: String, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val name = rememberTextFieldState(old?.name.orEmpty())
    val issuer = rememberTextFieldState(old?.issuer.orEmpty())
    val client = rememberTextFieldState(old?.clientId.orEmpty())
    val secret = rememberTextFieldState()
    var isPkce by rememberSaveable { mutableStateOf(old?.hasSecret == false) }
    var newPeople by rememberSaveable { mutableStateOf(old?.newPeople ?: false) }
    var isOn by rememberSaveable { mutableStateOf(old?.isOn ?: true) }
    var isRemoving by rememberSaveable { mutableStateOf(false) }
    val doing = rememberDoing()
    if (old != null && isRemoving) {
        return Confirm(
            stringResource(R.string.remove_title, old.name),
            stringResource(R.string.sso_remove_text, old.people),
            stringResource(R.string.remove),
            { isRemoving = false }
        ) {
            raff.login.api.delete<Unit>("admin/sso/${old.id}")
            raff.answers.sso().load()
            onClose()
        }
    }
    val hadSecret = old != null && old.hasSecret != false
    val isSecretFine = isPkce || hadSecret || secret.text.isNotBlank()
    val isFull = listOf(name, issuer, client).all { it.text.isNotBlank() } && isSecretFine
    Dialog(old?.name ?: stringResource(R.string.sso_add), onClose, stringResource(R.string.save), {
        doing.start(onClose) {
            val new = SaveSso(
                clientId = client.text.toString(),
                isOn = isOn,
                issuer = issuer.text.toString().trim(),
                name = name.text.toString(),
                newPeople = newPeople,
                clientSecret = secret.text.toString().ifBlank { null },
                withoutSecret = isPkce
            )
            raff.login.api.patient().put("admin/sso", new)
            raff.answers.sso().load()
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = isFull) {
        if (address.isNotEmpty()) {
            val callback = "${address.trimEnd('/')}/api/sso/callback"
            Text(stringResource(R.string.sso_callback), color = Look.colours.mute, style = Look.body)
            SelectionContainer {
                Text(
                    callback,
                    Modifier.fillMaxWidth().background(Look.colours.panel, Look.control).padding(14.dp, 13.dp),
                    Look.colours.ink,
                    style = Look.body
                )
            }
            Button(stringResource(R.string.copy_link), Modifier.fillMaxWidth()) { raff.actions.copy(callback) }
        }
        val words = rememberKeyboard(isName = true)
        val plain = rememberKeyboard(KeyboardType.Uri)
        Field(stringResource(R.string.name), name, hint = stringResource(R.string.sso_name_hint), keyboard = words)
        if (old == null) {
            val hint = if (issuer.text.startsWith("http://")) R.string.sso_unsafe else R.string.sso_issuer_hint
            Field(stringResource(R.string.sso_issuer), issuer, hint = stringResource(hint), keyboard = plain)
        }
        Field(stringResource(R.string.sso_client), client, keyboard = plain)
        Text(stringResource(R.string.sso_method), color = Look.colours.ink, style = Look.body)
        OneOf(listOf(false to stringResource(R.string.sso_secret), true to "PKCE"), isPkce) { isPkce = it }
        if (isPkce) {
            Text(stringResource(R.string.sso_pkce_hint), color = Look.colours.mute, style = Look.body)
        } else {
            val stays = if (hadSecret) stringResource(R.string.sso_secret_stays) else null
            val hidden = rememberKeyboard(KeyboardType.Password)
            Field(stringResource(R.string.sso_secret), secret, hint = stays, keyboard = hidden, isHidden = true)
        }
        CheckLine(stringResource(R.string.sso_new_people), stringResource(R.string.sso_new_people_hint), newPeople) {
            newPeople = it
        }
        CheckLine(stringResource(R.string.sso_is_on), stringResource(R.string.sso_is_on_hint), isOn) { isOn = it }
        if (old != null) {
            Button(stringResource(R.string.remove), Modifier.fillMaxWidth(), ButtonLook.Danger) { isRemoving = true }
        }
    }
}

@Composable
fun MailPart() {
    val raff = LocalContext.current.raff
    val mail = raff.answers.mail()
    val email = LocalAccount.current.email
    var isEditing by rememberSaveable { mutableStateOf(false) }
    val testing = rememberDoing()
    val sent = stringResource(R.string.mail_sent, email)
    Part(R.string.email, R.string.mail_text)
    Loaded(mail, 1) { now ->
        val server = now.server
        val fixed = stringResource(R.string.is_fixed).takeIf { now.isFixed }
        val hint = if (server == null) {
            stringResource(R.string.mail_none_text)
        } else {
            LocalWords.current.line(server.host, fixed)
        }
        val name = server?.from ?: stringResource(R.string.mail_none)
        if (now.isFixed) {
            IconRow({ LineIcon(Icons.mail) }, name, hint = hint)
        } else {
            val does = stringResource(if (server == null) R.string.set_up else R.string.change)
            MoreRow(Icons.mail, name, hint, does = does) { isEditing = true }
        }
        val last = now.trouble?.let { stringResource(R.string.mail_trouble, it) }
        Trouble(testing.trouble ?: last, Modifier.padding(16.dp, 8.dp))
        if (server != null) {
            Button(stringResource(R.string.mail_test), Modifier.padding(4.dp), ButtonLook.Plain, testing.isBusy) {
                testing.start {
                    try {
                        raff.login.api.patient().post<Unit, Unit>("admin/mail/test", Unit)
                        raff.notices.tell(sent)
                    } finally {
                        mail.load()
                    }
                }
            }
        }
        if (isEditing) {
            MailDialog(server, {
                isEditing = false
            }) { raff.notices.tell(sent) }
        }
    }
}

@Composable
private fun MailDialog(old: MailServer?, onClose: () -> Unit, onSent: () -> Unit) {
    val raff = LocalContext.current.raff
    val from = rememberTextFieldState(old?.from.orEmpty())
    val host = rememberTextFieldState(old?.host.orEmpty())
    val port = rememberTextFieldState(old?.port?.toString().orEmpty())
    val user = rememberTextFieldState(old?.user.orEmpty())
    val password = rememberTextFieldState()
    var security by rememberSaveable { mutableStateOf(old?.security ?: Security.tls) }
    var isRemoving by rememberSaveable { mutableStateOf(false) }
    val doing = rememberDoing()
    if (isRemoving) {
        return Confirm(
            stringResource(R.string.mail_remove_title),
            stringResource(R.string.mail_remove_text),
            stringResource(R.string.remove),
            { isRemoving = false }
        ) {
            raff.login.api.delete<Unit>("admin/mail")
            raff.answers.mail().load()
            onClose()
        }
    }
    Dialog(stringResource(R.string.email), onClose, stringResource(R.string.mail_save), {
        doing.start({
            onClose()
            onSent()
        }) {
            val new = MailServer(
                from = from.text.toString(),
                host = host.text.toString(),
                password = password.text.toString().ifEmpty { null },
                port = port.text.toString().toIntOrNull(),
                security = security,
                user = user.text.toString()
            )
            raff.login.api.patient().put("admin/mail", new)
            raff.answers.mail().load()
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = from.text.isNotBlank() && host.text.isNotBlank()) {
        val plain = rememberKeyboard(KeyboardType.Uri)
        val email = rememberKeyboard(KeyboardType.Email)
        Field(
            stringResource(R.string.mail_from),
            from,
            keyboard = email
        )
        Field(stringResource(R.string.mail_host), host, example = "smtp.example.com", keyboard = plain)
        Text(stringResource(R.string.mail_security), color = Look.colours.ink, style = Look.body)
        val kinds = listOf(
            Security.tls to "TLS",
            Security.starttls to "STARTTLS",
            Security.none to stringResource(R.string.mail_unsafe)
        )
        OneOf(kinds, security) { security = it }
        val usual = mapOf(Security.tls to "465", Security.starttls to "587", Security.none to "25")
        val digits = rememberKeyboard(KeyboardType.Number)
        Field(stringResource(R.string.mail_port), port, example = usual.getValue(security), keyboard = digits)
        Field(stringResource(R.string.mail_user), user, keyboard = plain)
        val stays = if (old?.user.isNullOrEmpty()) null else stringResource(R.string.sso_secret_stays)
        val hidden = rememberKeyboard(KeyboardType.Password)
        Field(stringResource(R.string.password), password, hint = stays, keyboard = hidden, isHidden = true)
        if (old != null) {
            Button(stringResource(R.string.remove), Modifier.fillMaxWidth(), ButtonLook.Danger) { isRemoving = true }
        }
    }
}
