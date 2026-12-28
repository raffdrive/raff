package app.raffdrive.photos

import android.Manifest.permission.ACCESS_MEDIA_LOCATION
import android.Manifest.permission.POST_NOTIFICATIONS
import android.Manifest.permission.READ_EXTERNAL_STORAGE
import android.Manifest.permission.READ_MEDIA_IMAGES
import android.Manifest.permission.READ_MEDIA_VIDEO
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.os.Build
import androidx.room3.withWriteTransaction
import app.raffdrive.api.models.IfExists
import app.raffdrive.going.Going
import app.raffdrive.login.Account
import app.raffdrive.net.json
import app.raffdrive.store.Batch
import app.raffdrive.store.Photo
import app.raffdrive.store.Setting
import app.raffdrive.store.Store
import app.raffdrive.store.Upload
import app.raffdrive.uploads.Uploads
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable

/** Where they go. The ID stays the same when somebody gives the folder another name or moves it. */
@Serializable
data class PhotoFolder(val id: String, val name: String)

/** What somebody chose. It stays on this phone. */
@Serializable
data class PhotoChoice(
    val isOn: Boolean = false,
    val onlyWifi: Boolean = true,
    /** The IDs of the albums. Without a choice it is what the camera takes. */
    val albums: Set<String>? = null,
    /** Without one nothing goes: nobody chose it yet, or it is gone. */
    val folder: PhotoFolder? = null
)

/** The phone did not let us look for a long time, so these waited. */
@Serializable
data class Held(
    val count: Int,
    val since: Long,
    /** Somebody saw it once. It stays until they looked at why. */
    val isTold: Boolean = false
)

data class PhotoState(val done: Int, val waiting: Int, val now: Going)

/** Photos and films go to the server by themselves, each of them once. */
class AutoUpload(
    private val context: Context,
    private val store: Store,
    private val life: CoroutineScope,
    val uploads: Uploads,
    private val now: () -> Long = System::currentTimeMillis,
    private val account: suspend () -> Account?
) {
    private val settings = store.settings()
    private val known = store.photos()
    private val gallery = Gallery(context)
    private val turn = Mutex()

    /** Nothing for the few milliseconds until the phone says it. */
    val choice = settings.follow(NAME).distinctUntilChanged()
        .map { known ->
            known?.let { runCatching { json.decodeFromString<PhotoChoice>(it) }.getOrNull() }
                ?: PhotoChoice()
        }
        .stateIn(life, SharingStarted.Eagerly, null)

    /** All that were found, and those that still wait. */
    val state = combine(known.count(), uploads.now) { all, now ->
        PhotoState(all - now.all + now.finished - now.failed, now.all - now.finished, now)
    }

    val needsFolder get() = choice.value.let { it != null && it.isOn && it.folder == null }

    val held = settings.follow(HELD).distinctUntilChanged().map {
        it?.let { known -> json.decodeFromString<Held>(known) }
    }

    suspend fun toldHeld() = turn.withLock {
        val held = held.first() ?: return@withLock
        settings.set(Setting(HELD, json.encodeToString(held.copy(isTold = true))))
    }

    suspend fun forgetHeld() = turn.withLock { settings.forget(HELD) }

    suspend fun isOn() = chosen().isOn

    private suspend fun chosen() = choice.first { it != null }!!

    suspend fun change(how: (PhotoChoice) -> PhotoChoice) {
        turn.withLock { changeNow(how) }
        look()
    }

    private suspend fun changeNow(how: (PhotoChoice) -> PhotoChoice) {
        val before = chosen()
        val next = how(before)
        settings.set(Setting(NAME, json.encodeToString(next)))
        choice.first { it == next }
        if (next.isOn && !before.isOn) LookWork.begin(context)
        if (!next.isOn) LookWork.end(context)
        // Nothing waits for us while it is off.
        if (next.isOn != before.isOn) forgetLooks()
        if (next.isOn != before.isOn || next.albums != before.albums || next.folder?.id != before.folder?.id) {
            // Those that did not go yet are found again, if they are still wanted.
            uploads.cancel { known.forgetUnfinished() }
        }
        if (next.onlyWifi != before.onlyWifi) uploads.beginAgain()
    }

    /** The server does not take anything for this folder any more. The photos wait until there is another one. */
    suspend fun lostFolder(id: String) {
        turn.withLock {
            val before = chosen()
            if (before.folder?.id != id) return
            val next = before.copy(folder = null)
            settings.set(Setting(NAME, json.encodeToString(next)))
            choice.first { it == next }
        }
        // Whoever says it is one of those that stop now.
        life.launch {
            turn.withLock { if (chosen().folder == null) uploads.cancel { known.forgetUnfinished() } }
        }
    }

    /** The phone can forget to wake us, for example after an update. */
    suspend fun wakeUp() {
        if (isOn()) LookWork.begin(context)
        look()
    }

    /** Which of the photos on this phone may we see? */
    fun maySee(): Boolean = toSee.all(::has)

    private fun has(permission: String) = context.checkSelfPermission(permission) == PERMISSION_GRANTED

    suspend fun albums(): List<Album> = withContext(Dispatchers.IO) {
        val isNew = isNew()
        gallery.albums(isNew)
    }

    /** With another date alone it is still the same: phones correct dates, and other apps move photos. */
    private suspend fun isNew(): (Shot) -> Boolean {
        val done = known.all().associateBy { it.uri }
        return {
            val before = done["${it.uri}"]
            before == null || (before.changedAt != it.changedAt && before.bytes != it.bytes)
        }
    }

    /** Is there a new one? Then it goes as soon as there is a network for it. */
    suspend fun look(): Unit = turn.withLock {
        val choice = chosen()
        if (account() == null || !choice.isOn) return
        val lookedAt = settings.get(LOOKED)?.toLongOrNull()
        val now = now()
        val folder = choice.folder
        if (!maySee() || folder == null) return settings.set(Setting(LOOKED, "$now"))
        val isNew = isNew()
        val albums = choice.albums ?: gallery.albums(isNew).filter(Album::isCamera).map(Album::id).toSet()
        val new = gallery.shots().filter { it.album in albums && isNew(it) }
        for (some in new.chunked(200)) {
            // Both or none of them: then none is forgotten and none goes twice, whatever happens now.
            store.withWriteTransaction {
                store.waiting().add(some.map { toUpload(it, folder.id) })
                known.add(some.map { Photo("${it.uri}", it.changedAt, it.bytes) })
            }
        }
        if (lookedAt != null) noteHeld(new.filter { it.addedAt > lookedAt - 1000 && it.addedAt < now - LONG })
        settings.set(Setting(LOOKED, "$now"))
        uploads.tryAgain()
    }

    /** A phone wakes us within a minute or so. Some do not, for example after somebody swiped the app away. */
    private suspend fun noteHeld(late: List<Shot>) {
        if (late.isEmpty()) return
        val before = held.first()
        val since = minOf(late.minOf { it.addedAt }, before?.since ?: Long.MAX_VALUE)
        settings.set(Setting(HELD, json.encodeToString(Held(late.size + (before?.count ?: 0), since))))
    }

    private suspend fun forgetLooks() {
        settings.forget(LOOKED)
        settings.forget(HELD)
    }

    private fun toUpload(it: Shot, folder: String): Upload {
        val month = MONTH.format(Instant.ofEpochMilli(it.takenAt ?: it.changedAt).atZone(ZoneId.systemDefault()))
        return Upload(
            batch = Batch.Photos,
            uri = "${it.uri}",
            folder = folder,
            path = "$month/${it.name.replace('/', '_')}",
            bytes = it.bytes,
            changedAt = it.changedAt,
            // Many cameras begin again at 1, and nobody is there to ask.
            ifExists = IfExists.keepBoth
        )
    }

    suspend fun forgetAll() = turn.withLock {
        LookWork.end(context)
        settings.forget(NAME)
        forgetLooks()
        uploads.cancel()
        known.clear()
    }

    companion object {
        private const val NAME = "photos"
        private const val LOOKED = "looked for photos"
        private const val HELD = "photos held back"

        /** So late is not normal any more. */
        private const val LONG = 60 * 60 * 1000L

        private val MONTH = DateTimeFormatter.ofPattern("yyyy/MM", Locale.ROOT)

        private val toSee = if (Build.VERSION.SDK_INT >= 33) {
            listOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO)
        } else {
            listOf(READ_EXTERNAL_STORAGE)
        }

        /** What the phone has to allow. The place of a photo is part of it, and stays in it. */
        val needed = buildList {
            addAll(toSee)
            if (Build.VERSION.SDK_INT >= 29) add(ACCESS_MEDIA_LOCATION)
            // To say when it does not work. It goes without that too.
            if (Build.VERSION.SDK_INT >= 33) add(POST_NOTIFICATIONS)
        }
    }
}
