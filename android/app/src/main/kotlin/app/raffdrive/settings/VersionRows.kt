package app.raffdrive.settings

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import app.raffdrive.BuildConfig
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.MoreRow

/** Which version this app and the server have, and whether there is a newer one. */
@Composable
fun VersionRows() {
    val context = LocalContext.current
    val answer = remember { context.raff.answers.versions() }
    LaunchedEffect(answer) { answer.load() }
    val newest = answer.now?.newest
    val store = "https://play.google.com/store/apps/details?id=${context.packageName}"
    VersionRow(
        Icons.kept,
        stringResource(R.string.version_app),
        BuildConfig.VERSION_NAME,
        newest?.app ?: newest?.version, // a server from before 0.1.1 only says its own
        newest?.forApp == true
    ) { context.open(if (context.isFromStore()) store else newest?.link) }
    val server = answer.now?.server ?: " " // its room is there from the start
    VersionRow(Icons.server, stringResource(R.string.server), server, newest?.version, newest?.forServer == true) {
        context.open(newest?.link)
    }
}

@Composable
private fun VersionRow(icon: Int, name: String, now: String, newest: String?, isOld: Boolean, open: () -> Unit) {
    if (isOld && newest != null) {
        val hint = stringResource(R.string.version_newer, now, newest)
        MoreRow(icon, name, hint, does = stringResource(R.string.whats_new), open = open)
    } else {
        val hint = if (newest == null) now else stringResource(R.string.version_newest, now)
        IconRow({ LineIcon(icon) }, name, hint = hint)
    }
}

private fun Context.open(link: String?) {
    if (link != null) browse(link, raff.notices::tell)
}

/** Then its updates come from there too. */
private fun Context.isFromStore(): Boolean {
    @Suppress("DEPRECATION") // the new way only came with Android 11
    val from = packageManager.getInstallerPackageName(packageName)
    return from == "com.android.vending"
}
