package app.raffdrive

import android.content.ContentResolver
import android.content.Intent
import android.database.SQLException
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.browser.auth.AuthTabColorSchemeParams
import androidx.browser.auth.AuthTabIntent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.IntentCompat
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import app.raffdrive.api.models.News
import app.raffdrive.files.LocalHere
import app.raffdrive.files.quietly
import app.raffdrive.login.LocalAccount
import app.raffdrive.login.LocalBrowser
import app.raffdrive.login.LoginScreen
import app.raffdrive.login.Who
import app.raffdrive.net.Refused
import app.raffdrive.net.json
import app.raffdrive.news.Push
import app.raffdrive.news.lead
import app.raffdrive.news.leads
import app.raffdrive.settings.Behind
import app.raffdrive.ui.Hue
import app.raffdrive.ui.Look
import app.raffdrive.ui.Theme
import app.raffdrive.ui.explain
import app.raffdrive.uploads.SendWork
import java.io.IOException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var problem by mutableStateOf<String?>(null)
    private val browser = AuthTabIntent.registerActivityResultLauncher(this) { it.resultUri?.let(::comeBack) }

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen().setKeepOnScreenCondition {
            raff.login.who.value == Who.Unknown ||
                raff.choices.now.value == null
        }
        super.onCreate(savedInstanceState)
        // The clock and the battery are always white, because the bar above is dark in every colour.
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT))
        if (savedInstanceState == null) open(intent)
        lifecycleScope.launch { repeatOnLifecycle(Lifecycle.State.STARTED) { followFiles() } }
        setContent {
            val choices by raff.choices.now.collectAsStateWithLifecycle()
            Look(choices?.theme ?: Theme.System, choices?.hue ?: Hue.Blue) {
                val who by raff.login.who.collectAsStateWithLifecycle()
                when (val now = who) {
                    Who.Unknown -> Unit

                    Who.Nobody -> LoginScreen(raff.login, null, problem, ::logInAt)

                    is Who.LoggedOut -> LoginScreen(raff.login, now.account, problem, ::logInAt)

                    is Who.Somebody -> {
                        val stays by raff.kept.now.collectAsStateWithLifecycle()
                        CompositionLocalProvider(
                            LocalAccount provides now.account,
                            LocalHere provides stays.here,
                            LocalBrowser provides ::logInAt
                        ) {
                            Behind(choices?.isLocked == true) { Places(now) }
                        }
                    }
                }
            }
        }
    }

    /** What is new shows by itself as long as somebody looks, and right after the network is back. */
    private suspend fun followFiles() {
        val connectivity = getSystemService(ConnectivityManager::class.java)
        val watch = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                raff.files.lookAgain()
                raff.life.launch { raff.goAgain() }
            }
            override fun onLost(network: Network) = raff.files.lookAgain()
        }
        connectivity.registerDefaultNetworkCallback(watch)
        raff.isSeen = true
        try {
            raff.login.who.collectLatest {
                if (it is Who.Somebody) raff.life.launch { quietly { raff.login.lookAgain() } }
                while (it is Who.Somebody) {
                    try {
                        raff.files.follow()
                    } catch (error: SQLException) {
                        // What is here already can be seen also on a full phone.
                        raff.broke(error)
                        delay(60_000)
                    }
                }
            }
        } finally {
            raff.isSeen = false
            connectivity.unregisterNetworkCallback(watch)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        open(intent)
    }

    private fun open(intent: Intent) {
        // Browsers without the newer way give the code to whoever opens such an address.
        intent.data?.takeIf { it.scheme == SCHEME }?.let(::comeBack)
        if (intent.action == SendWork.SHOW_PHOTOS) raff.showsPhotos.value = true
        if (intent.action == Push.SHOW) {
            val about = intent.getStringExtra(Push.NEWS)
            // Another app could send this too, with anything in it.
            val news = about?.let { runCatching { json.decodeFromString<News>(it) }.getOrNull() }
            if (news?.leads == true) raff.lead(news) else raff.actions.toOpen.value = Place.News
        }
        val stream = Intent.EXTRA_STREAM
        val shared = when (intent.action) {
            Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, stream, Uri::class.java))
            Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(intent, stream, Uri::class.java)
            else -> null
        }
        // Another app must not send us our own files, such as the key of this phone.
        val others = shared?.filter {
            it.scheme == ContentResolver.SCHEME_CONTENT &&
                it.authority?.startsWith(packageName) == false
        }
        if (others.isNullOrEmpty()) {
            if (intent.action in setOf(Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE)) {
                raff.notices.tell(getString(R.string.share_only_files))
            }
        } else {
            raff.shared.value = others
        }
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
                val says = if (isLate) getString(R.string.login_late) else resources.explain(error)
                if (raff.login.who.value is Who.Somebody) raff.notices.tell(says) else problem = says
            }
        }
    }

    private companion object {
        const val SCHEME = "app.raffdrive"
    }
}
