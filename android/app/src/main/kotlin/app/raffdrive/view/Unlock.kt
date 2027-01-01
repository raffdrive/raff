package app.raffdrive.view

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Field
import app.raffdrive.ui.Look
import app.raffdrive.ui.OnDark

/** Older phones can only open a PDF without a password. For every other document, the server does it. */
val canUnlock get() = Build.VERSION.SDK_INT >= 35

/** Asks for the password of a file. It is forgotten when the file is closed. */
@Composable
fun Unlock(why: Locked, onSend: (String) -> Unit) = OnDark {
    val text = rememberTextFieldState()
    val focus = remember { FocusRequester() }
    // Every answer is a new one.
    var isBusy by remember(why) { mutableStateOf(false) }

    fun send() {
        if (text.text.isEmpty() || isBusy) return
        isBusy = true
        onSend(text.text.toString())
    }
    Column(
        Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(24.dp),
        Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally
    ) {
        Text(stringResource(R.string.pdf_locked), color = Look.colours.ink, style = Look.title)
        Field(
            stringResource(R.string.password),
            text,
            Modifier.widthIn(max = 360.dp).fillMaxWidth().focusRequester(focus),
            keyboard = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
            isHidden = true,
            onDone = ::send
        )
        if (why.wasWrong && !isBusy) {
            Text(
                stringResource(R.string.pdf_wrong_password),
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                Look.colours.danger,
                style = Look.body
            )
        }
        Button(stringResource(R.string.open), look = ButtonLook.Main, isBusy = isBusy, onClick = ::send)
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}
