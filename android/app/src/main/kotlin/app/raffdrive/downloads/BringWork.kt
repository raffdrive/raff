package app.raffdrive.downloads

import android.content.Context
import android.content.res.Resources
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.raffdrive.R
import app.raffdrive.files.quietly
import app.raffdrive.going.Going
import app.raffdrive.going.LongWork
import app.raffdrive.going.more
import app.raffdrive.login.Who
import app.raffdrive.raff
import app.raffdrive.ui.Words
import java.time.Duration
import java.util.concurrent.TimeUnit

/** How many of how many, or what came of it. */
fun Resources.brought(now: Going): String {
    fun some(plural: Int, count: Int) = getQuantityString(plural, count, count)
    return when {
        now.reading != null -> getString(R.string.download_reading)
        !now.isOver -> getQuantityString(R.plurals.download_now, now.all, now.done, now.all)
        now.done > 0 -> some(R.plurals.download_done, now.done)
        else -> getString(R.string.download_none)
    }
}

/** Goes on with downloads while nobody looks, and begins again when the network is back. */
class BringWork(context: Context, work: WorkerParameters) :
    LongWork(context, work, 5, "downloads" to R.string.downloads) {
    private val downloads = context.raff.downloads
    private val resources get() = applicationContext.resources

    override val isWorthIt get() = now().let { it.isShown && !it.isOver }

    override fun title() = resources.brought(now())
    override fun text() = resources.more(now(), Words(applicationContext))
    override fun now() = downloads.now.value
    override suspend fun finish() = downloads.finish()

    /** Whoever waited for it did something else meanwhile. */
    override suspend fun result(): String? {
        val now = now()
        return when {
            applicationContext.raff.isSeen || !now.isShown -> null
            now.failed > 0 -> resources.getQuantityString(R.plurals.download_failed, now.failed, now.failed)
            else -> resources.brought(now)
        }
    }

    companion object {
        fun enqueue(context: Context) {
            val work = OneTimeWorkRequestBuilder<BringWork>()
                .setConstraints(Constraints(requiredNetworkType = NetworkType.CONNECTED))
                .setBackoffCriteria(BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS)
                .build()
            WorkManager.getInstance(context)
                .enqueueUniqueWork("downloads", ExistingWorkPolicy.APPEND_OR_REPLACE, work)
        }
    }
}

/** Every few hours, what stays on this phone becomes what it is on the server. */
class KeepWork(context: Context, work: WorkerParameters) : CoroutineWorker(context, work) {
    override suspend fun doWork(): Result {
        val raff = applicationContext.raff
        if (raff.login.accountOnceKnown() == null || raff.login.who.value is Who.LoggedOut) return Result.success()
        quietly { raff.files.askNow() }
        raff.kept.renew()
        return Result.success()
    }

    companion object {
        private const val NOW_AND_THEN = "kept files now and then"

        fun turn(context: Context, isOn: Boolean) {
            val phone = WorkManager.getInstance(context)
            if (!isOn) {
                phone.cancelUniqueWork(NOW_AND_THEN)
                return
            }
            val work = PeriodicWorkRequestBuilder<KeepWork>(Duration.ofHours(6))
                .setConstraints(Constraints(requiredNetworkType = NetworkType.UNMETERED)).build()
            phone.enqueueUniquePeriodicWork(NOW_AND_THEN, ExistingPeriodicWorkPolicy.KEEP, work)
        }
    }
}
