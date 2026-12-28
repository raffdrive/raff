package app.raffdrive.going

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.raffdrive.raff
import java.time.Duration

/** Asks a server that was away whether it is back. Nobody notices, unless there is something to do then. */
class LaterWork(context: Context, work: WorkerParameters) : CoroutineWorker(context, work) {
    override suspend fun doWork(): Result {
        val raff = applicationContext.raff
        if (!raff.isThere()) return Result.retry()
        raff.goAgain()
        return Result.success()
    }

    companion object {
        const val NAME = "go on later"
        private val PAUSE = Duration.ofMinutes(15)

        fun enqueue(context: Context) {
            val work = OneTimeWorkRequestBuilder<LaterWork>()
                .setConstraints(Constraints(requiredNetworkType = NetworkType.CONNECTED))
                .setInitialDelay(PAUSE)
                .setBackoffCriteria(BackoffPolicy.LINEAR, PAUSE)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(NAME, ExistingWorkPolicy.REPLACE, work)
        }
    }
}
