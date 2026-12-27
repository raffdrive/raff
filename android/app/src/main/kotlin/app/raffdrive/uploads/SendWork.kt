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
import androidx.work.workDataOf
import app.raffdrive.MainActivity
import app.raffdrive.R
import app.raffdrive.login.Who
import app.raffdrive.raff
import app.raffdrive.store.Batch
import app.raffdrive.store.isNewDay
import app.raffdrive.ui.Words
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Keeps the app awake while something is on its way, and wakes it up again when the network is back. */
class SendWork(context: Context, work: WorkerParameters) : CoroutineWorker(context, work) {
    private val isPhotos = work.inputData.getBoolean(PHOTOS, false)
    private val uploads = context.raff.run { if (isPhotos) photos.uploads else uploads }
    private val id = if (isPhotos) 3 else 1
    private val notes = context.getSystemService(NotificationManager::class.java)

    override suspend fun doWork(): Result = coroutineScope {
        val isInFront = try {
            // A few new photos are done before anybody could read about them.
            val isWorthIt = !isPhotos || uploads.now.value.let { it.bytes - it.arrived > MUCH }
            if (isWorthIt) setForeground(getForegroundInfo())
            isWorthIt
        } catch (error: IllegalStateException) {
            // Woken up in the background, some phones do not allow it. Then it has ten minutes at a time.
            Log.i("Raff", "uploads in short steps: ${error.message}")
            false
        }
        val teller = launch {
            while (isInFront) {
                delay(1000)
                notes.notify(id, note())
            }
        }
        uploads.finish()
        teller.cancel()
        tellIfNeeded()
        Result.success()
    }

    override suspend fun getForegroundInfo(): ForegroundInfo {
        val name = applicationContext.getString(R.string.uploads)
        notes.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
        return ForegroundInfo(id, note(), type)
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
    private suspend fun tellIfNeeded() {
        val raff = applicationContext.raff
        val now = uploads.now.value
        val resources = applicationContext.resources
        val text = when {
            raff.isSeen -> null
            raff.login.who.value is Who.LoggedOut -> resources.getString(R.string.upload_logged_out)
            now.taken > 0 -> resources.getQuantityString(R.plurals.upload_asks, now.taken, now.taken)
            now.failed > 0 -> resources.getQuantityString(R.plurals.upload_failed, now.failed, now.failed)
            else -> null
        } ?: return
        // Photos try again every few hours. Once a day is enough to say that it does not work.
        if (isPhotos && !raff.store.settings().isNewDay("told about photos")) return
        notes.notify(id + 1, builder().setAutoCancel(true).setContentTitle(text).build())
    }

    companion object {
        private const val CHANNEL = "uploads"
        private const val PHOTOS = "photos"
        private const val MUCH = 50_000_000

        fun enqueue(context: Context, batch: Batch, onlyWifi: Boolean = false, hasNewRules: Boolean = false) {
            val isPhotos = batch == Batch.Photos
            val network = if (onlyWifi) NetworkType.UNMETERED else NetworkType.CONNECTED
            val work = OneTimeWorkRequestBuilder<SendWork>()
                .setConstraints(Constraints(requiredNetworkType = network))
                .setInputData(workDataOf(PHOTOS to isPhotos))
                .setBackoffCriteria(BackoffPolicy.LINEAR, 10, TimeUnit.SECONDS)
                .build()
            val how = when {
                hasNewRules -> ExistingWorkPolicy.REPLACE

                // It takes along whatever is new by then.
                isPhotos -> ExistingWorkPolicy.KEEP

                else -> ExistingWorkPolicy.APPEND_OR_REPLACE
            }
            WorkManager.getInstance(context).enqueueUniqueWork("uploads ${batch.name}", how, work)
        }
    }
}
