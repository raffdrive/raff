package app.raffdrive.news

import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import androidx.annotation.StringRes
import androidx.core.app.NotificationCompat
import app.raffdrive.MainActivity
import app.raffdrive.R
import app.raffdrive.api.models.MyPush
import app.raffdrive.api.models.NewPush
import app.raffdrive.api.models.News
import app.raffdrive.going.note
import app.raffdrive.login.Login
import app.raffdrive.login.Who
import app.raffdrive.net.json
import app.raffdrive.raff
import app.raffdrive.store.Setting
import app.raffdrive.store.Settings
import java.io.IOException
import java.time.Instant
import java.time.LocalDate
import kotlin.coroutines.resume
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.Serializable
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

/** This phone cannot get messages right now. */
class NoPush(@param:StringRes val why: Int) : IOException()

/**
 * News while the app is closed, without staying awake for it. They come through the push service of
 * the phone: that of Google, or an app for UnifiedPush. It cannot read them, only this phone has the key.
 */
class Push(
    private val context: Context,
    private val settings: Settings,
    private val login: Login,
    private val life: CoroutineScope
) {
    val isOn = settings.follow(NAME).map { it != null }.stateIn(life, SharingStarted.Eagerly, false)

    /** Somebody just turned it on and waits for the answer of the push service. */
    @Volatile private var turning: CompletableDeferred<Unit>? = null
    private val notes = context.getSystemService(NotificationManager::class.java)

    /** Once a day, and after every login. A push service may forget a phone, and the server too. */
    suspend fun follow(): Nothing = login.who.collectLatest {
        if (it !is Who.Somebody || settings.get(NAME) == null) return@collectLatest
        // Not each time the phone wakes the app up for a moment.
        val now = "${LocalDate.now()} ${it.account.key.hashCode()}"
        if (settings.get(CHECKED) == now) return@collectLatest
        try {
            signUp()
            settings.set(Setting(CHECKED, now))
        } catch (_: IOException) {
            // The next start tries it again.
        }
    }

    /** The phone may ask which push service it should be, if there are several. */
    suspend fun turnOn(activity: Activity) {
        val isThere = withContext(Dispatchers.Main) {
            suspendCancellableCoroutine { waits ->
                // The answer can come after they left, or twice.
                UnifiedPush.tryUseCurrentOrDefaultDistributor(activity) { if (waits.isActive) waits.resume(it) }
            }
        }
        if (!isThere) throw NoPush(R.string.push_no_service)
        val answer = CompletableDeferred<Unit>()
        turning = answer
        try {
            signUp()
            withTimeoutOrNull(20_000) { answer.await() } ?: throw NoPush(R.string.push_no_answer)
        } finally {
            turning = null
        }
    }

    suspend fun turnOff() {
        login.api.delete<Unit>("news/push")
        end()
    }

    private suspend fun signUp() = withContext(Dispatchers.IO) {
        UnifiedPush.register(context, vapid = login.api.get<MyPush>("news/push").key)
    }

    private suspend fun end() = withContext(Dispatchers.IO) {
        settings.forget(NAME)
        UnifiedPush.unregister(context)
    }

    /** Where the server has to send them. The push service can change it at any time. */
    fun take(endpoint: PushEndpoint) = life.launch {
        val keys = endpoint.pubKeySet
        if (keys == null || (turning == null && settings.get(NAME) == null)) return@launch
        try {
            val place = NewPush(endpoint = endpoint.url, key = keys.pubKey, auth = keys.auth)
            login.api.run { ask<Unit>("PUT", "news/push", say(place)) }
            settings.set(Setting(NAME, ""))
            turning?.complete(Unit)
        } catch (error: IOException) {
            turning?.completeExceptionally(error)
        }
    }

    fun fail(reason: FailedReason) {
        val why = if (reason == FailedReason.NETWORK) R.string.offline_problem else R.string.push_no_answer
        turning?.completeExceptionally(NoPush(why))
    }

    /** The push service is gone from this phone. */
    fun lost() = life.launch {
        settings.forget(NAME)
        try {
            login.api.delete<Unit>("news/push")
        } catch (_: IOException) {
            // The server notices it with the next message.
        }
    }

    fun tell(message: String) = life.launch {
        // One of a newer server can be of a kind that this app does not know.
        val news = runCatching { json.decodeFromString<News>(message) }.getOrNull() ?: return@launch
        val others = json.decodeFromString<Others>(message).others
        // Whoever has the app open sees it there.
        if (settings.get(NAME) == null || context.raff.isSeen) return@launch
        val open = Intent(context, MainActivity::class.java).setAction(SHOW)
        // More than one thing: the whole list.
        if (others == 0) open.putExtra(NEWS, message)
        val title = context.resources.title(news, others)
        // Android cuts a title after one line, so a sentence without anything below it stands there itself.
        val below = context.resources.text(news)
        val text = below ?: title
        val channel = CHANNEL to R.string.news
        val note = context.note(channel, open, NotificationManager.IMPORTANCE_DEFAULT, news.id.hashCode())
            .setContentTitle(title.takeIf { below != null })
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setWhen(Instant.parse(news.at).toEpochMilli())
            .setAutoCancel(true)
            .setOnlyAlertOnce(true) // one that comes twice makes one sound
        notes.notify(news.id, ID, note.build())
    }

    /** They were read in the app. */
    fun clear() = notes.activeNotifications.filter { it.id == ID }.forEach { notes.cancel(it.tag, ID) }

    suspend fun forgetAll() {
        clear()
        if (settings.get(NAME) != null) end()
    }

    /** So many more of the same kind came at the same time. */
    @Serializable
    private data class Others(val others: Int = 0)

    companion object {
        /** Somebody pressed a message: what it is about, or else the list. */
        const val SHOW = "app.raffdrive.SHOW_NEWS"
        const val NEWS = "news"
        private const val NAME = "push"
        private const val CHECKED = "push checked"
        private const val CHANNEL = "news"
        private const val ID = 100
    }
}

/** The phone wakes this up when a message comes. */
class NewsService : PushService() {
    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        raff.push.take(endpoint)
    }

    override fun onMessage(message: PushMessage, instance: String) {
        if (message.decrypted) raff.push.tell(message.content.decodeToString())
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) = raff.push.fail(reason)

    override fun onUnregistered(instance: String) {
        raff.push.lost()
    }
}
