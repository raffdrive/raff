package app.raffdrive.ui

import android.content.res.Resources
import app.raffdrive.R
import app.raffdrive.login.NoRaff
import app.raffdrive.net.NoRoom
import app.raffdrive.net.Refused
import app.raffdrive.net.ServerTooOld
import app.raffdrive.net.Strange
import app.raffdrive.news.NoPush
import app.raffdrive.uploads.Unreadable
import java.net.SocketTimeoutException

/** What to tell a person when something did not work: what happened, and what they can do. */
fun Resources.explain(error: Throwable, offline: Int = R.string.offline_problem): String = when (error) {
    is NoRaff -> getString(R.string.server_unknown)

    is Strange -> getString(R.string.too_old)

    is ServerTooOld -> getString(R.string.server_too_old)

    is Refused -> when {
        error.status == 426 -> getString(R.string.app_too_old)

        error.status == 429 -> getString(R.string.too_many_tries)

        error.status == 507 -> getString(R.string.no_room)

        // With these two, Raff knows why: another server does not answer, or too many want the same.
        error.status >= 500 && error.status !in 502..503 -> getString(R.string.server_problem)

        else -> error.message?.ifEmpty { null } ?: getString(R.string.server_problem)
    }

    is Unreadable -> getString(R.string.upload_unreadable)

    is NoPush -> getString(error.why)

    is NoRoom -> getString(R.string.phone_full)

    is SocketTimeoutException -> getString(R.string.slow_problem)

    else -> getString(offline)
}
