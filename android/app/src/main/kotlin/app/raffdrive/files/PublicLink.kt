package app.raffdrive.files

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.PublicLink as Link
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Bone
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Field
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** The server says "no link" with nothing, but nothing also means that nobody asked yet. */
class LinkNow(val link: Link?)

private enum class Rule { Password, End }

/** For everybody who has it, without an account. */
@Composable
fun PublicLink(item: Entry, isSaid: Boolean) {
    val context = LocalContext.current
    val raff = context.raff
    val words = LocalWords.current
    val answer = remember(item.id) { raff.answers.link(item.id) }
    LaunchedEffect(answer) { answer.load() }
    val doing = rememberDoing()
    var asked by remember { mutableStateOf<Rule?>(null) }
    var isEnding by remember { mutableStateOf(false) }
    var isTyping by remember { mutableStateOf<Rule?>(null) }
    val path = "items/${item.id}/link"

    fun showNew(link: Link?) {
        answer.now = LinkNow(link)
        raff.life.launch {
            raff.answers.access(item.id).load()
            quietly { raff.files.askNow() }
        }
    }

    /** What is not said stays as it is. */
    fun save(rules: Map<String, String?>) = doing.start {
        val said = JsonObject(rules.mapValues { JsonPrimitive(it.value) })
        showNew(raff.login.api.run { ask<Link>("PUT", path, say(said)) })
    }

    Column(Modifier.padding(horizontal = 16.dp)) {
        Section(stringResource(R.string.public_link))
        Text(
            stringResource(R.string.public_link_text),
            Modifier.padding(bottom = 12.dp),
            Look.colours.mute,
            style = Look.body
        )
    }
    val now = answer.now
    val link = now?.link
    Column(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(8.dp)) {
        if (now == null) {
            // Without a network, one sentence for the whole page is enough.
            if (answer.trouble != null && !isSaid) return@Column Again(answer)
            if (answer.trouble != null) return@Column
            return@Column Skeleton { Bone(Modifier.fillMaxWidth().height(48.dp), Look.control) }
        }
        if (link == null) {
            Button(stringResource(R.string.public_link_make), isBusy = doing.isBusy) { save(emptyMap()) }
        } else {
            Text(
                link.address,
                Modifier.fillMaxWidth().background(Look.colours.panel, Look.control).padding(14.dp, 13.dp),
                Look.colours.ink,
                style = Look.body,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(stringResource(R.string.copy_link), Modifier.weight(1f), ButtonLook.Main) {
                    raff.actions.copy(link.address)
                }
                Button(stringResource(R.string.send_link), Modifier.weight(1f)) { context.sendText(link.address) }
            }
            if (link.isOver) Trouble(stringResource(R.string.link_over))
        }
        Trouble(doing.trouble)
    }
    if (link == null) return

    val end = link.expiresAt?.let { Instant.parse(it) }
    val change = stringResource(R.string.change)
    MoreRow(
        Icons.password,
        stringResource(R.string.password),
        stringResource(if (link.hasPassword) R.string.is_set else R.string.is_not_set),
        does = change
    ) { if (link.hasPassword) asked = Rule.Password else isTyping = Rule.Password }
    MoreRow(
        Icons.expires,
        stringResource(R.string.link_end),
        end?.let { words.day(it.toEpochMilli()) } ?: stringResource(R.string.never),
        does = change
    ) { if (end != null) asked = Rule.End else isTyping = Rule.End }
    val opened = link.lastOpenedAt?.let { Instant.parse(it) }
    IconRow(
        { LineIcon(Icons.look) },
        stringResource(R.string.link_opened),
        hint = if (opened == null) {
            stringResource(R.string.link_opened_never)
        } else {
            val times = pluralStringResource(R.plurals.times, link.opened.toInt(), link.opened)
            stringResource(R.string.link_opened_times, times, words.short(opened.toEpochMilli()))
        }
    )
    Button(
        stringResource(R.string.public_link_remove),
        Modifier.padding(4.dp, 8.dp),
        ButtonLook.PlainDanger
    ) { isEnding = true }
    if (isEnding) {
        Confirm(
            stringResource(R.string.public_link_remove_title),
            stringResource(R.string.public_link_remove_text),
            stringResource(R.string.public_link_remove),
            { isEnding = false }
        ) {
            raff.login.api.delete<Unit>(path)
            showNew(null)
        }
    }

    asked?.let { rule ->
        val name = stringResource(if (rule == Rule.Password) R.string.password else R.string.link_end)
        Drawer(name, { asked = null }) { close ->
            DrawerItem(Icons.rename, stringResource(R.string.change)) { close { isTyping = rule } }
            DrawerItem(Icons.close, stringResource(R.string.remove), isDanger = true) {
                close { save(if (rule == Rule.Password) mapOf("password" to "") else mapOf("expiresAt" to null)) }
            }
        }
    }
    when (isTyping) {
        Rule.Password -> PasswordDialog({ isTyping = null }) { save(mapOf("password" to it)) }
        Rule.End -> EndDialog(end, { isTyping = null }) { save(mapOf("expiresAt" to it.toString())) }
        null -> {}
    }
}

val Link.isOver get() = expiresAt != null && Instant.parse(expiresAt) < Instant.now()

/** It is not hidden: whoever makes it has to send it to somebody. */
@Composable
private fun PasswordDialog(onClose: () -> Unit, save: (String) -> Unit) {
    val text = rememberTextFieldState()
    val isGood = text.text.length >= SHORTEST
    val focus = remember { FocusRequester() }

    fun go() {
        if (!isGood) return
        save(text.text.toString())
        onClose()
    }
    Dialog(stringResource(R.string.link_password), onClose, stringResource(R.string.save), ::go, isEnabled = isGood) {
        Field(
            stringResource(R.string.password),
            text,
            Modifier.focusRequester(focus),
            hint = stringResource(R.string.link_password_hint),
            keyboard = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
            onDone = ::go
        )
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}

private const val SHORTEST = 6

/** The whole day still counts, where this person is. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EndDialog(end: Instant?, onClose: () -> Unit, save: (Instant) -> Unit) {
    val zone = ZoneId.systemDefault()
    val today = LocalDate.now(zone)
    fun millis(day: LocalDate) = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    val state = rememberDatePickerState(
        end?.atZone(zone)?.toLocalDate()?.let(::millis),
        yearRange = today.year..today.year + 20,
        selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis >= millis(today)
        }
    )
    val colours = DatePickerDefaults.colors(containerColor = Look.colours.paper)
    DatePickerDialog(
        onClose,
        {
            Button(
                stringResource(R.string.save),
                look = ButtonLook.Main,
                isEnabled = state.selectedDateMillis != null
            ) {
                val day = Instant.ofEpochMilli(state.selectedDateMillis!!).atZone(ZoneOffset.UTC).toLocalDate()
                save(day.atTime(23, 59, 59).atZone(zone).toInstant())
                onClose()
            }
        },
        dismissButton = { Button(stringResource(R.string.cancel), look = ButtonLook.Plain, onClick = onClose) },
        shape = Look.panel,
        tonalElevation = 0.dp,
        colors = colours
    ) {
        // Only the days. What was chosen is easy to see there.
        val scroll = Modifier.verticalScroll(rememberScrollState())
        DatePicker(state, scroll, colors = colours, title = null, headline = null, showModeToggle = false)
    }
}

/** To any other app that can send something. */
fun Context.sendText(text: String) = startActivity(
    Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null)
)
