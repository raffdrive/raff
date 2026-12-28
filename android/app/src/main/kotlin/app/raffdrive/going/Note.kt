package app.raffdrive.going

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.app.PendingIntent.FLAG_UPDATE_CURRENT
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import app.raffdrive.R

/** The beginning of a note above, where the phone shows them. Notes with different `code`s lead to different places. */
fun Context.note(
    channel: Pair<String, Int>,
    open: Intent,
    importance: Int = NotificationManager.IMPORTANCE_LOW,
    code: Int = 0
): NotificationCompat.Builder {
    val (name, says) = channel
    getSystemService(NotificationManager::class.java)
        .createNotificationChannel(NotificationChannel(name, getString(says), importance))
    return NotificationCompat.Builder(this, name)
        .setSmallIcon(R.drawable.star_plain)
        .setColor(getColor(R.color.bar))
        .setContentIntent(PendingIntent.getActivity(this, code, open, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT))
}
