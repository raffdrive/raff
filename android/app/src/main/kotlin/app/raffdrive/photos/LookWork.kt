package app.raffdrive.photos

import android.content.Context
import android.provider.MediaStore.Images
import android.provider.MediaStore.Video
import android.util.Log
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.raffdrive.raff
import java.time.Duration

/** The phone wakes us up when there is a new photo, and every few hours in case it forgot to. */
class LookWork(context: Context, work: WorkerParameters) : CoroutineWorker(context, work) {
    override suspend fun doWork(): Result {
        val photos = applicationContext.raff.photos
        // First: what is taken while we look wakes us up again.
        if (NEXT in tags && photos.isOn()) waitForNext(applicationContext)
        try {
            photos.look()
        } catch (error: RuntimeException) {
            // The gallery of the phone did not answer, or it is full. If this one failed, so would the next one.
            Log.w("Raff", "cannot look for photos", error)
        }
        return Result.success()
    }

    companion object {
        private const val NEXT = "next photo"
        private const val NOW_AND_THEN = "photos now and then"

        fun begin(context: Context) {
            waitForNext(context, ExistingWorkPolicy.KEEP)
            val work = PeriodicWorkRequestBuilder<LookWork>(Duration.ofHours(4)).build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(NOW_AND_THEN, ExistingPeriodicWorkPolicy.KEEP, work)
        }

        fun end(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(NEXT)
            WorkManager.getInstance(context).cancelUniqueWork(NOW_AND_THEN)
        }

        private fun waitForNext(
            context: Context,
            how: ExistingWorkPolicy = ExistingWorkPolicy.APPEND_OR_REPLACE
        ) {
            val newOne = Constraints.Builder()
                .addContentUriTrigger(Images.Media.EXTERNAL_CONTENT_URI, true)
                .addContentUriTrigger(Video.Media.EXTERNAL_CONTENT_URI, true)
                // Somebody who takes one often takes a few.
                .setTriggerContentUpdateDelay(Duration.ofSeconds(5))
                .setTriggerContentMaxDelay(Duration.ofMinutes(1))
                .build()
            val work = OneTimeWorkRequestBuilder<LookWork>().addTag(NEXT).setConstraints(newOne).build()
            WorkManager.getInstance(context).enqueueUniqueWork(NEXT, how, work)
        }
    }
}
