package app.raffdrive.login

import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Field
import app.raffdrive.ui.Look
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.explain
import java.io.IOException
import kotlinx.coroutines.launch

/** Which server? The rest happens in the browser. */
@Composable
fun LoginScreen(login: Login, known: Account?, problem: String?, open: (Uri) -> Unit) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val address = rememberTextFieldState(known?.address?.removePrefix("https://")?.trimEnd('/') ?: "")
    var trouble by rememberSaveable { mutableStateOf<String?>(null) }

    /** Without encryption they have to say yes first, once. */
    var isWarned by rememberSaveable { mutableStateOf(false) }
    var isBusy by remember { mutableStateOf(false) }

    fun go() {
        if (address.text.isBlank() || isBusy) return
        isBusy = true
        trouble = null
        scope.launch {
            try {
                val door = login.find(address.text.toString())
                when {
                    !door.start.isSetUp -> trouble = resources.getString(R.string.server_new)

                    door.isOpenToAll && !isWarned -> {
                        isWarned = true
                        trouble = resources.getString(R.string.server_open)
                    }

                    else -> open(login.leave(door))
                }
            } catch (error: IOException) {
                trouble = resources.explain(error, R.string.server_unreachable)
            } catch (_: ActivityNotFoundException) {
                trouble = resources.getString(R.string.login_no_browser)
            } finally {
                isBusy = false
            }
        }
    }

    Column(Modifier.fillMaxSize().background(Look.colours.paper)) {
        Box(Modifier.fillMaxWidth().background(Look.colours.bar).statusBarsPadding().padding(8.dp, 4.dp)) {
            Image(painterResource(R.drawable.star), null, Modifier.size(56.dp))
        }
        Column(
            Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).navigationBarsPadding()
                .padding(16.dp, 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Column(Modifier.widthIn(max = 400.dp).fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
                Text(
                    stringResource(R.string.server_title),
                    Modifier.semantics {
                        heading()
                    },
                    Look.colours.ink,
                    style = Look.title
                )
                Text(
                    stringResource(if (known == null) R.string.server_text else R.string.logged_out),
                    Modifier.padding(bottom = 16.dp),
                    Look.colours.mute,
                    style = Look.body
                )
                Field(
                    stringResource(R.string.server_address),
                    address,
                    example = stringResource(R.string.server_example),
                    keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                    onDone = ::go
                )
                Trouble(trouble ?: problem)
                Button(
                    stringResource(if (isWarned && trouble != null) R.string.go_on_anyway else R.string.go_on),
                    Modifier.fillMaxWidth(),
                    ButtonLook.Main,
                    isBusy,
                    address.text.isNotBlank(),
                    ::go
                )
            }
        }
    }
}
