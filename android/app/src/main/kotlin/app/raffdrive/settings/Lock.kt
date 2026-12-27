package app.raffdrive.settings

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.Look

/** Only who can unlock this phone gets in: with a finger, a face, or the code of the phone. */
class Lock(private val context: Context) {
    private var leftAt = 0L

    /** Somebody showed a moment ago that this is their phone. */
    var isOpen by mutableStateOf(false)

    /** Nothing if this phone has no lock of its own. */
    fun question(): Intent? {
        val title = context.getString(R.string.lock_title)
        // The newer way needs another kind of window and a library, and asks for the same on every version.
        @Suppress("DEPRECATION")
        return context.getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent(title, null)
    }

    fun leave() {
        leftAt = SystemClock.elapsedRealtime()
    }

    /** Whoever only took a photo or picked a file meanwhile is still the same person. */
    fun comeBack() {
        if (SystemClock.elapsedRealtime() - leftAt > SHORT) isOpen = false
    }

    private companion object {
        const val SHORT = 60_000
    }
}

/** What is behind the lock, if there is one. Whoever comes back finds everything as it was. */
@Composable
fun Behind(isLocked: Boolean, content: @Composable () -> Unit) {
    val lock = LocalContext.current.raff.lock
    val holder = rememberSaveableStateHolder()
    LifecycleStartEffect(Unit) {
        lock.comeBack()
        onStopOrDispose { lock.leave() }
    }
    if (isLocked) HideFromOthers()
    if (isLocked && !lock.isOpen) Closed() else holder.SaveableStateProvider("behind", content)
}

/** The list of open apps shows a small picture of each one. Not of this one. */
@Composable
private fun HideFromOthers() {
    val activity = LocalActivity.current ?: return
    DisposableEffect(activity) {
        hide(activity, true)
        onDispose { hide(activity, false) }
    }
}

private fun hide(activity: Activity, isHidden: Boolean) {
    val secret = WindowManager.LayoutParams.FLAG_SECURE
    when {
        Build.VERSION.SDK_INT >= 33 -> activity.setRecentsScreenshotEnabled(!isHidden)
        isHidden -> activity.window.addFlags(secret)
        else -> activity.window.clearFlags(secret)
    }
}

@Composable
private fun Closed() {
    val lock = LocalContext.current.raff.lock
    val ask = rememberLauncherForActivityResult(StartActivityForResult()) {
        if (it.resultCode == Activity.RESULT_OK) lock.isOpen = true
    }

    fun open() {
        val question = lock.question()
        // Somebody took the lock of the phone away. Then there is nothing to ask for.
        if (question == null) lock.isOpen = true else ask.launch(question)
    }
    LaunchedEffect(Unit) { open() }
    Column(
        Modifier.fillMaxSize().background(Look.colours.bar).safeDrawingPadding(),
        Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally
    ) {
        Image(painterResource(R.drawable.star), null, Modifier.size(104.dp))
        Text(
            stringResource(R.string.locked),
            Modifier.semantics { heading() },
            Look.colours.barInk,
            style = Look.title
        )
        Button(stringResource(R.string.unlock), Modifier.widthIn(min = 200.dp), onClick = ::open)
    }
}
