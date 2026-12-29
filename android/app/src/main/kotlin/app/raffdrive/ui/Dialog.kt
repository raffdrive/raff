@file:OptIn(ExperimentalMaterial3Api::class)

package app.raffdrive.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.raffdrive.R

/** Where somebody types or decides something. A press next to it does nothing. */
@Composable
fun Dialog(
    title: String,
    onClose: () -> Unit,
    yes: String,
    onYes: () -> Unit,
    look: ButtonLook = ButtonLook.Main,
    isBusy: Boolean = false,
    isEnabled: Boolean = true,
    no: String = stringResource(R.string.cancel),
    /** Stands above the buttons, so somebody sees it wherever they are in a long window. */
    trouble: String? = null,
    content: @Composable () -> Unit
) = Window(title, onClose, {
    Trouble(trouble, Modifier.padding(24.dp, 8.dp))
    FlowRow(Modifier.fillMaxWidth().padding(16.dp, 4.dp), Arrangement.spacedBy(8.dp, Alignment.End)) {
        Button(no, look = ButtonLook.Plain, onClick = onClose)
        Button(yes, look = look, isBusy = isBusy, isEnabled = isEnabled, onClick = onYes)
    }
}) { Column(Modifier.padding(horizontal = 24.dp).padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) { content() } }

/** A question that only its answers close: each of them is a line of its own. */
@Composable
fun MustChoose(title: String, content: @Composable ColumnScope.() -> Unit) = Window(title, null, {}, content)

/** With a keyboard, a phone on its side has hardly any room. The buttons always stay, and the rest scrolls. */
@Composable
private fun Window(
    title: String,
    onClose: (() -> Unit)?,
    buttons: @Composable () -> Unit,
    content: @Composable ColumnScope.() -> Unit
) = BasicAlertDialog(
    { onClose?.invoke() },
    Modifier.safeDrawingPadding(),
    DialogProperties(onClose != null, dismissOnClickOutside = false, decorFitsSystemWindows = false)
) {
    val edge = if (Look.isLow) 6.dp else 20.dp
    // In the dark there is no shadow to see, so a thin line shows where it ends.
    val line = if (Look.colours.isDark) Look.colours.line else Color.Transparent
    Column(
        Modifier.clip(Look.panel).background(Look.colours.paper).border(1.dp, line, Look.panel).padding(vertical = edge)
    ) {
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            Text(
                title,
                Modifier.padding(horizontal = 24.dp).padding(bottom = 8.dp).semantics { heading() },
                Look.colours.ink,
                style = Look.subtitle.asWritten()
            )
            content()
        }
        buttons()
    }
}

/** One name, for something new or something that is there. `save` may take a moment and may fail. */
@Composable
fun NameDialog(
    title: String,
    yes: String,
    name: String,
    onClose: () -> Unit,
    /** The name is only an idea. */
    isNew: Boolean = false,
    save: suspend (String) -> Unit
) {
    val doing = rememberDoing()
    // Whoever renames a photo keeps its ending.
    val end = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
    val text = rememberTextFieldState(name, TextRange(0, end))
    val focus = remember { FocusRequester() }
    val typed = text.text.toString().trim()

    fun go() {
        if (typed.isEmpty() || doing.isBusy) return
        if (typed == name && !isNew) return onClose()
        doing.start(onClose) { save(typed) }
    }
    Dialog(title, onClose, yes, ::go, isBusy = doing.isBusy, isEnabled = typed.isNotEmpty(), trouble = doing.trouble) {
        Field(
            stringResource(R.string.name),
            text,
            Modifier.focusRequester(focus),
            keyboard = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            onDone = ::go
        )
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}
