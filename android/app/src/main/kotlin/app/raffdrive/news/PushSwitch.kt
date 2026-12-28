package app.raffdrive.news

import android.Manifest.permission.POST_NOTIFICATIONS
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS
import android.provider.Settings.EXTRA_APP_PACKAGE
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Doing
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing

private class Turning(val isOn: Boolean, val isForbidden: Boolean, val doing: Doing, val press: () -> Unit)

/** Turns messages of this phone on and off, and asks the phone if that is allowed. */
@Composable
private fun rememberTurning(): Turning {
    val context = LocalContext.current
    val raff = context.raff
    val activity = LocalActivity.current
    val doing = rememberDoing()
    val forbidden = stringResource(R.string.push_forbidden)
    val change = stringResource(R.string.settings)
    val isOn by raff.push.isOn.collectAsStateWithLifecycle()
    fun isAllowed() = NotificationManagerCompat.from(context).areNotificationsEnabled()
    // Somebody can take it back at any time in the settings of the phone.
    var isAllowed by remember { mutableStateOf(isAllowed()) }
    LifecycleResumeEffect(Unit) {
        isAllowed = isAllowed()
        onPauseOrDispose {}
    }

    fun turnOn(activity: Activity) {
        if (isAllowed()) {
            doing.start {
                raff.push.turnOn(activity)
                raff.choices.change { it.copy(offersPush = false) } // asked once
            }
            return
        }
        val settings = Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, context.packageName)
        raff.notices.tell(forbidden, change) {
            activity.startActivity(settings)
        }
    }
    val ask = rememberLauncherForActivityResult(RequestPermission()) {
        isAllowed = isAllowed()
        activity?.let(::turnOn)
    }
    // It turns right away, and back if it does not work.
    var wanted by remember { mutableStateOf(false) }
    return Turning(if (doing.isBusy) wanted else isOn && isAllowed, isOn && !isAllowed, doing) {
        if (!doing.isBusy) wanted = !(isOn && isAllowed)
        when {
            doing.isBusy || activity == null -> Unit
            isOn && isAllowed -> doing.start { raff.push.turnOff() }
            Build.VERSION.SDK_INT >= 33 && !isAllowed -> ask.launch(POST_NOTIFICATIONS)
            else -> turnOn(activity)
        }
    }
}

@Composable
fun PushRow() {
    val turning = rememberTurning()
    val trouble = turning.doing.trouble
    MoreRow(
        Icons.bell,
        stringResource(R.string.push),
        trouble ?: stringResource(if (turning.isForbidden) R.string.push_forbidden else R.string.push_text),
        turning.isOn,
        isTrouble = trouble != null,
        open = turning.press
    )
}

/** Asked once, above the list. After that it is in the settings. */
@Composable
fun PushOffer() {
    val raff = LocalContext.current.raff
    val choices by raff.choices.now.collectAsStateWithLifecycle()
    val turning = rememberTurning()
    val isOver = turning.isOn && !turning.doing.isBusy
    if (choices?.offersPush != true || isOver) return
    Column(
        Modifier.padding(16.dp, 12.dp).fillMaxWidth().background(Look.colours.panel, Look.panel).padding(16.dp, 12.dp),
        Arrangement.spacedBy(6.dp)
    ) {
        Text(stringResource(R.string.push_offer), color = Look.colours.ink, style = Look.body)
        Trouble(turning.doing.trouble)
        Row(Modifier.align(Alignment.End), Arrangement.spacedBy(4.dp)) {
            Button(stringResource(R.string.not_now), look = ButtonLook.Plain) {
                raff.choices.change { it.copy(offersPush = false) }
            }
            Button(stringResource(R.string.switch_on), isBusy = turning.doing.isBusy, onClick = turning.press)
        }
    }
}
