package app.raffdrive.uploads

import android.content.Context
import android.content.Intent
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import app.raffdrive.MainActivity
import app.raffdrive.R
import app.raffdrive.going.LongWork
import app.raffdrive.going.more
import app.raffdrive.login.Who
import app.raffdrive.raff
import app.raffdrive.store.Batch
import app.raffdrive.store.isNewDay
import app.raffdrive.ui.Words
import java.util.concurrent.TimeUnit

/** Goes on with uploads while nobody looks, and begins again when the network is back. */
class SendWork(context: Context, work: WorkerParameters) :
    LongWork(context, work, if (work.isPhotos) 3 else 1, "uploads" to R.string.uploads) {
    private val isPhotos = work.isPhotos
    private val uploads = context.raff.run { if (isPhotos) photos.uploads else uploads }
    private val resources get() = applicationContext.resources

    /** Google Play allows this only for what somebody started. Photos go in steps of ten minutes instead. */
    override val isWorthIt get() = !isPhotos

    /** Photos have no line at the bottom of the app, so a press on the note shows how far they are. */
    override val open get() = if (isPhotos) showPhotos(applicationContext) else super.open

    override fun title() = resources.title(now())
    override fun text() = resources.more(now(), Words(applicationContext))
    override fun now() = uploads.now.value
    override suspend fun finish() = uploads.finish()

    /** Nobody looks, and it cannot go on alone. */
    override suspend fun result(): String? {
        val raff = applicationContext.raff
        val now = now()
        val text = when {
            raff.isSeen -> null
            raff.login.who.value is Who.LoggedOut -> resources.getString(R.string.upload_logged_out)
            isPhotos && raff.photos.needsFolder -> resources.getString(R.string.photos_need_folder)
            now.taken > 0 -> resources.getQuantityString(R.plurals.upload_asks, now.taken, now.taken)
            now.failed > 0 -> resources.getQuantityString(R.plurals.upload_failed, now.failed, now.failed)
            else -> null
        }
        // Photos try again every hour. Once a day is enough to say that it does not work.
        return text?.takeIf { !isPhotos || raff.store.settings().isNewDay("told about photos") }
    }

    companion object {
        const val SHOW_PHOTOS = "app.raffdrive.SHOW_PHOTOS"

        fun showPhotos(context: Context): Intent =
            Intent(context, MainActivity::class.java).setAction(SHOW_PHOTOS)

        private const val PHOTOS = "photos"
        private val WorkerParameters.isPhotos get() = inputData.getBoolean(PHOTOS, false)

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
