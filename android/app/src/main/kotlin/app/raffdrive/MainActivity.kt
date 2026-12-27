package app.raffdrive

import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.browser.auth.AuthTabColorSchemeParams
import androidx.browser.auth.AuthTabIntent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.files.Home
import app.raffdrive.login.LoginScreen
import app.raffdrive.login.Who
import app.raffdrive.net.Refused
import app.raffdrive.ui.Look
import app.raffdrive.ui.explain
import java.io.IOException
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var problem by mutableStateOf<String?>(null)
    private val browser = AuthTabIntent.registerActivityResultLauncher(this) { it.resultUri?.let(::comeBack) }

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen().setKeepOnScreenCondition { raff.login.who.value == Who.Unknown }
        super.onCreate(savedInstanceState)
        // The clock and the battery are always white, because the bar above is always blue.
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT))
        if (savedInstanceState == null) open(intent)
        setContent {
            Look {
                val who by raff.login.who.collectAsStateWithLifecycle()
                when (val now = who) {
                    Who.Unknown -> Unit
                    Who.Nobody -> LoginScreen(raff.login, null, problem, ::logInAt)
                    is Who.LoggedOut -> LoginScreen(raff.login, now.account, problem, ::logInAt)
                    is Who.Somebody -> Home(now)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        open(intent)
    }

    private fun open(intent: Intent) {
        // Browsers without the newer way give the code to whoever opens such an address.
        intent.data?.takeIf { it.scheme == SCHEME }?.let(::comeBack)
    }

    /** The page belongs to this app: no other one can catch what comes back from it, if the browser is new enough. */
    private fun logInAt(page: Uri) {
        problem = null
        val bar = AuthTabColorSchemeParams.Builder().setToolbarColor(getColor(R.color.bar)).build()
        AuthTabIntent.Builder().setDefaultColorSchemeParams(bar).build().launch(browser, page, SCHEME)
    }

    private fun comeBack(from: Uri) {
        raff.life.launch {
            try {
                raff.login.comeBack(from)
            } catch (error: IOException) {
                val isLate = error is Refused && error.status == 409
                problem = if (isLate) getString(R.string.login_late) else resources.explain(error)
            }
        }
    }

    private companion object {
        const val SCHEME = "app.raffdrive"
    }
}
