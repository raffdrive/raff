package app.raffdrive.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.raffdrive.R
import java.io.IOException
import kotlinx.coroutines.launch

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
    content: @Composable () -> Unit
) {
    AlertDialog(
        onClose,
        { Button(yes, look = look, isBusy = isBusy, isEnabled = isEnabled, onClick = onYes) },
        dismissButton = { Button(no, look = ButtonLook.Plain, onClick = onClose) },
        title = { Text(title, color = Look.colours.ink, style = Look.subtitle) },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                content()
            }
        },
        shape = Look.panel,
        containerColor = Look.colours.paper,
        tonalElevation = 0.dp,
        properties = DialogProperties(dismissOnClickOutside = false)
    )
}

/** One name, for something new or something that is there. `save` may take a moment and may fail. */
@Composable
fun NameDialog(title: String, yes: String, name: String, onClose: () -> Unit, save: suspend (String) -> Unit) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    // Whoever renames a photo keeps its ending.
    val end = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
    val text = rememberTextFieldState(name, TextRange(0, end))
    val focus = remember { FocusRequester() }
    var trouble by remember { mutableStateOf<String?>(null) }
    var isBusy by remember { mutableStateOf(false) }
    val typed = text.text.toString().trim()

    fun go() {
        if (typed.isEmpty() || isBusy) return
        if (typed == name) return onClose()
        isBusy = true
        scope.launch {
            try {
                save(typed)
                onClose()
            } catch (error: IOException) {
                trouble = resources.explain(error)
            } finally {
                isBusy = false
            }
        }
    }
    Dialog(title, onClose, yes, ::go, isBusy = isBusy, isEnabled = typed.isNotEmpty()) {
        Field(
            stringResource(R.string.name),
            text,
            Modifier.focusRequester(focus),
            keyboard = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            onDone = ::go
        )
        Trouble(trouble)
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}
