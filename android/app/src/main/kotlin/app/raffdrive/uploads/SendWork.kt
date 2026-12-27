package app.raffdrive.uploads

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.raffdrive.MainActivity
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Words
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Keeps the app awake while something is on its way, and wakes it up again when the network is back. */
class SendWork(context: Context, work: WorkerParameters) : CoroutineWorker(context, work) {
    private val uploads = context.raff.uploads
    private val notes = context.getSystemService(NotificationManager::class.java)

    override suspend fun doWork(): Result = coroutineScope {
        val isInFront = try {
            setForeground(getForegroundInfo())
            true
        } catch (error: IllegalStateException) {
            // Woken up in the background, some phones do not allow it. Then it has ten minutes at a time.
            Log.i("Raff", "uploads in short steps: ${error.message}")
            false
        }
        val teller = launch {
            while (isInFront) {
                delay(1000)
                notes.notify(ID, note())
            }
        }
        uploads.start(isAwake = true).join()
        teller.cancel()
        tellIfNeeded()
        Result.success()
    }

    override suspend fun getForegroundInfo(): ForegroundInfo {
        val name = applicationContext.getString(R.string.uploads)
        notes.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
        return ForegroundInfo(ID, note(), type)
    }

    private fun builder() = NotificationCompat.Builder(applicationContext, CHANNEL)
        .setSmallIcon(R.drawable.star_plain)
        .setColor(applicationContext.getColor(R.color.bar))
        .setContentIntent(
            PendingIntent.getActivity(
                applicationContext,
                0,
                Intent(applicationContext, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE
            )
        )

    private fun note() = uploads.now.value.let { now ->
        val words = Words(applicationContext)
        builder().setOngoing(true).setOnlyAlertOnce(true).setSilent(true)
            .setContentTitle(applicationContext.resources.title(now))
            .setContentText(applicationContext.resources.more(now, words))
            .setProgress(100, (now.part * 100).toInt(), now.reading != null)
            .build()
    }

    /** Nobody looks, and it cannot go on alone. */
    private fun tellIfNeeded() {
        val now = uploads.now.value
        val resources = applicationContext.resources
        if (now.failed + now.taken == 0 || applicationContext.raff.isSeen) return
        val text = if (now.taken > 0) {
            resources.getQuantityString(R.plurals.upload_asks, now.taken, now.taken)
        } else {
            resources.getQuantityString(R.plurals.upload_failed, now.failed, now.failed)
        }
        notes.notify(ID + 1, builder().setAutoCancel(true).setContentTitle(text).build())
    }

    companion object {
        private const val CHANNEL = "uploads"
        private const val ID = 1

        fun enqueue(context: Context) {
            val work = OneTimeWorkRequestBuilder<SendWork>()
                .setConstraints(Constraints(requiredNetworkType = NetworkType.CONNECTED))
                .setBackoffCriteria(BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork("uploads", ExistingWorkPolicy.APPEND_OR_REPLACE, work)
        }
    }
}
