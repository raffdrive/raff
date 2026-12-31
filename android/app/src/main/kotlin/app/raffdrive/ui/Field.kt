package app.raffdrive.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.raffdrive.R

/** One line to type in. Its name stands above it, like on the website, and stays there. */
@Composable
fun Field(
    name: String,
    text: TextFieldState,
    modifier: Modifier = Modifier,
    example: String? = null,
    hint: String? = null,
    keyboard: KeyboardOptions = KeyboardOptions.Default,
    @DrawableRes icon: Int? = null,
    /** A secret. Only a press on the eye shows it. */
    isHidden: Boolean = false,
    onDone: () -> Unit = {}
) {
    Column(modifier, Arrangement.spacedBy(6.dp)) {
        Text(
            name,
            Modifier.clearAndSetSemantics {
            },
            Look.colours.ink,
            style = Look.body,
            fontWeight = FontWeight.Medium
        )
        val typed = Look.name.copy(fontWeight = FontWeight.Normal)
        val field = Modifier.fillMaxWidth().semantics { contentDescription = name }
        val below: @Composable (() -> Unit)? = hint?.let { { Text(it, color = Look.colours.mute, style = Look.small) } }
        if (isHidden) {
            var isShown by rememberSaveable { mutableStateOf(false) }
            val does = stringResource(if (isShown) R.string.password_hide else R.string.password_show)
            OutlinedSecureTextField(
                text,
                field,
                textStyle = typed,
                trailingIcon = { IconButton(if (isShown) Icons.hide else Icons.look, does) { isShown = !isShown } },
                supportingText = below,
                textObfuscationMode = if (isShown) TextObfuscationMode.Visible else TextObfuscationMode.RevealLastTyped,
                keyboardOptions = keyboard,
                onKeyboardAction = { onDone() },
                shape = Look.control
            )
            return@Column
        }
        OutlinedTextField(
            text,
            field,
            textStyle = typed,
            placeholder = example?.let { { Text(it, color = Look.colours.mute, style = typed) } },
            leadingIcon = icon?.let { { Icon(painterResource(it), null, Modifier.size(20.dp), Look.colours.mute) } },
            supportingText = below,
            keyboardOptions = keyboard,
            onKeyboardAction = { onDone() },
            lineLimits = TextFieldLineLimits.SingleLine,
            shape = Look.control
        )
    }
}

/** The keyboard for what somebody types here, with a key that leads to the next field. */
@Composable
fun rememberKeyboard(kind: KeyboardType = KeyboardType.Text, isName: Boolean = false) = remember(kind, isName) {
    val letters = if (isName) KeyboardCapitalization.Sentences else KeyboardCapitalization.None
    KeyboardOptions(letters, autoCorrectEnabled = isName, keyboardType = kind, imeAction = ImeAction.Next)
}

/** Yes or no, together with other fields. It counts when they are sent, and not at once like a switch. */
@Composable
fun CheckLine(name: String, hint: String?, isOn: Boolean, isEnabled: Boolean = true, onChange: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().clip(Look.control)
        .toggleable(isOn, isEnabled, Role.Checkbox, onValueChange = onChange).padding(vertical = 8.dp),
    Arrangement.spacedBy(14.dp)
) {
    Checkbox(isOn, null, Modifier.size(22.dp), isEnabled)
    Column(Modifier.weight(1f)) {
        Text(name, color = Look.colours.ink, style = Look.body, fontWeight = FontWeight.Medium)
        if (hint != null) Text(hint, color = Look.colours.mute, style = Look.small)
    }
}
