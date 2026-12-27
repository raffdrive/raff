package app.raffdrive.going

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import app.raffdrive.MainActivity
import app.raffdrive.R
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Keeps the app awake while something is on its way, and shows how far it is above, where the phone does. */
abstract class LongWork(
    context: Context,
    work: WorkerParameters,
    /** This one is for how far it is, and the next one for what somebody has to know at the end. */
    private val id: Int,
    private val channel: Pair<String, Int>
) : CoroutineWorker(context, work) {
    private val notes = context.getSystemService(NotificationManager::class.java)

    /** Something so short is done before anybody could read about it. */
    protected open val isWorthIt = true

    protected abstract fun title(): String
    protected abstract fun text(): String
    protected abstract fun now(): Going

    /** Comes back when there is nothing more to do. */
    protected abstract suspend fun finish()

    /** What somebody has to know who does not look right now. */
    protected abstract suspend fun result(): String?

    override suspend fun doWork(): Result = coroutineScope {
        val isInFront = try {
            if (isWorthIt) setForeground(getForegroundInfo())
            isWorthIt
        } catch (error: IllegalStateException) {
            // Woken up in the background, some phones do not allow it. Then it has ten minutes at a time.
            Log.i("Raff", "work in short steps: ${error.message}")
            false
        }
        val teller = launch {
            while (isInFront) {
                delay(1000)
                notes.notify(id, note())
            }
        }
        finish()
        teller.cancel()
        if (notes.areNotificationsEnabled()) {
            result()?.let {
                notes.notify(id + 1, builder().setAutoCancel(true).setContentTitle(it).build())
            }
        }
        Result.success()
    }

    override suspend fun getForegroundInfo(): ForegroundInfo {
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
        return ForegroundInfo(id, note(), type)
    }

    private fun builder(): NotificationCompat.Builder {
        val (name, says) = channel
        notes.createNotificationChannel(
            NotificationChannel(name, applicationContext.getString(says), NotificationManager.IMPORTANCE_LOW)
        )
        val open = Intent(applicationContext, MainActivity::class.java)
        return NotificationCompat.Builder(applicationContext, name)
            .setSmallIcon(R.drawable.star_plain)
            .setColor(applicationContext.getColor(R.color.bar))
            .setContentIntent(PendingIntent.getActivity(applicationContext, 0, open, PendingIntent.FLAG_IMMUTABLE))
    }

    private fun note() = builder().setOngoing(true).setOnlyAlertOnce(true).setSilent(true)
        .setContentTitle(title())
        .setContentText(text())
        .setProgress(100, (now().part * 100).toInt(), now().reading != null)
        .build()
}
