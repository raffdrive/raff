package app.raffdrive.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/** One line to type in. Its name stands above it, like on the website, and stays there. */
@Composable
fun Field(
    name: String,
    text: TextFieldState,
    modifier: Modifier = Modifier,
    example: String? = null,
    hint: String? = null,
    keyboard: KeyboardOptions = KeyboardOptions.Default,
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
        OutlinedTextField(
            text,
            Modifier.fillMaxWidth().semantics { contentDescription = name },
            textStyle = typed,
            placeholder = example?.let { { Text(it, color = Look.colours.mute, style = typed) } },
            supportingText = hint?.let { { Text(it, color = Look.colours.mute, style = Look.small) } },
            keyboardOptions = keyboard,
            onKeyboardAction = { onDone() },
            lineLimits = TextFieldLineLimits.SingleLine,
            shape = Look.control
        )
    }
}
