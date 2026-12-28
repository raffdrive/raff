package app.raffdrive.files

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.net.toUri
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Back
import app.raffdrive.api.models.Copied
import app.raffdrive.api.models.CopyInto
import app.raffdrive.api.models.NewPlace
import app.raffdrive.api.models.PublicLink
import app.raffdrive.api.models.Unpacked
import app.raffdrive.api.models.Version
import app.raffdrive.downloads.Downloads
import app.raffdrive.downloads.Outside
import app.raffdrive.net.Api
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Notices
import app.raffdrive.ui.explain
import java.io.IOException
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.launch

/**
 * What somebody can do with files. All of it shows at once. Then a line says what happened, often with
 * a way back, and it also goes on when somebody leaves the screen.
 */
class Actions(
    private val context: Context,
    private val files: Files,
    private val life: CoroutineScope,
    private val api: () -> Api,
    private val notices: Notices,
    private val outside: Outside,
    private val downloads: Downloads
) {
    private suspend fun place(id: String, new: NewPlace) =
        api().run { ask<Unit>("PATCH", "items/$id", say(new)) }

    /** Throws if the server does not want this name. */
    suspend fun rename(item: Entry, name: String) {
        val new = item.copy(name = name, place = placeOf(name))
        files.change(listOf(item), { new }) { place(it.id, NewPlace(name = name)) }.trouble?.let { throw it }
    }

    /** Throws too. For other apps, which say it in their own way. */
    suspend fun moveNow(item: Entry, to: String) {
        files.change(listOf(item), { it.copy(folder = to) }) { place(it.id, NewPlace(to)) }.trouble?.let { throw it }
    }

    suspend fun removeNow(item: Entry) {
        files.change(listOf(item), { null }) { api().delete<Unit>("items/${it.id}") }.trouble?.let { throw it }
    }

    /** What worked. If something did not, a line says why. */
    private suspend fun change(items: List<Entry>, now: (Entry) -> Entry?, send: suspend (Entry) -> Unit) =
        files.change(items, now, send).run {
            if (trouble != null) notices.tell(context.resources.explain(trouble))
            done
        }

    fun move(items: List<Entry>, to: String, name: String) = life.launch {
        val moving = items.filter { it.id != to && it.folder != to }
        val done = change(moving, { it.copy(folder = to) }) { place(it.id, NewPlace(to)) }
        if (done.isEmpty()) return@launch
        val text = context.resources.getQuantityString(R.plurals.moved, done.size, done.size, done[0].name, name)
        // Whoever may not see where it was cannot put it back.
        if (done.any { it.folder == null }) return@launch notices.tell(text)
        notices.tell(text, context.resources.getString(R.string.undo)) {
            life.launch { change(done, { it }) { place(it.id, NewPlace(it.folder)) } }
        }
    }

    fun copy(items: List<Entry>, to: String, name: String) = life.launch {
        val say = context.resources
        // A folder with very many files takes the server a while.
        val patient = api().patient(10)
        val copies = ConcurrentHashMap<String, Copied>()
        val goesOn = {
            if (items.size == 1) {
                say.getString(R.string.copying, items[0].name, name)
            } else {
                say.getString(R.string.copying_some, copies.size, items.size, name)
            }
        }
        val failed = notices.tellWhile(goesOn) {
            files.each(items) { copies[it.id] = patient.post("items/${it.id}/copy", CopyInto(to)) }
        }
        files.inBackground { files.askNow() }
        val why = failed.values.firstOrNull()?.let(say::explain)
        if (copies.isEmpty()) return@launch notices.tell(why.orEmpty())
        val text = if (why == null) {
            say.getQuantityString(R.plurals.copied, copies.size, copies.size, copies.values.first().name, name)
        } else {
            say.getString(R.string.copied_some, copies.size, items.size, name) + " " + why
        }
        notices.tell(text, say.getString(R.string.undo)) { life.launch { takeAway(copies.values) } }
    }

    /** What is in a zip, into a new folder beside it. */
    fun unpack(zip: Entry) = life.launch {
        val say = context.resources
        val done = try {
            notices.tellWhile({ say.getString(R.string.unpacking, zip.name) }) {
                api().patient(10).ask<Unpacked>("POST", "files/${zip.id}/unpack")
            }
        } catch (error: IOException) {
            return@launch notices.tell(say.explain(error))
        } finally {
            files.inBackground { files.askNow() }
        }
        val why = done.stopped ?: done.problems.firstOrNull()?.run { "$path: $why" }
        val text = if (why == null) {
            say.getQuantityString(R.plurals.unpacked, done.files, done.files, done.name)
        } else {
            say.getString(R.string.unpacked_some, done.name) + " " + why
        }
        val folder = done.id ?: return@launch notices.tell(text)
        notices.tell(text, say.getString(R.string.open)) { toOpen.value = Place.Folder(folder, done.name) }
    }

    /** A place that somebody wants to go to, from wherever they are. */
    val toOpen = MutableStateFlow<Place?>(null)

    private suspend fun takeAway(copies: Collection<Copied>) {
        var trouble: IOException? = null
        for (it in copies) {
            try {
                api().delete<Unit>("items/${it.id}")
            } catch (error: IOException) {
                trouble = error
            }
        }
        if (trouble != null) notices.tell(context.resources.explain(trouble))
        files.inBackground { files.askNow() }
    }

    fun remove(items: List<Entry>) = life.launch {
        val done = change(items, { null }) { api().delete<Unit>("items/${it.id}") }
        if (done.isEmpty()) return@launch
        val text = context.resources.getQuantityString(R.plurals.removed, done.size, done.size, done[0].name)
        notices.tell(text, context.resources.getString(R.string.undo)) {
            life.launch { change(done, { it }) { bringBack(it.id) } }
        }
    }

    suspend fun bringBack(id: String): Back = api().ask("POST", "items/$id/restore")

    fun star(items: List<Entry>, isStarred: Boolean) = life.launch {
        change(items, { it.copy(isStarred = isStarred) }) {
            api().ask<Unit>(if (isStarred) "PUT" else "DELETE", "items/${it.id}/star")
        }
        files.inBackground { files.load(Lists.Starred) }
    }

    fun tag(items: List<Entry>, tag: String, isOn: Boolean) = life.launch {
        val now = { it: Entry ->
            it.copy(tags = (it.tagIds - tag + listOfNotNull(tag.takeIf { isOn })).joinToString(" "))
        }
        change(items.filter { (tag in it.tagIds) != isOn }, now) {
            api().ask<Unit>(if (isOn) "PUT" else "DELETE", "tags/$tag/items/${it.id}")
        }
        files.inBackground { files.loadTags() }
    }

    /** What waits until somebody allowed it. */
    val toSave = MutableStateFlow<(suspend () -> Unit)?>(null)

    fun save(items: List<Entry>) = saveIfAllowed {
        if (!downloads.save(items)) notices.tell(context.resources.getString(R.string.save_nothing))
    }

    fun saveVersion(item: Entry, version: Version) =
        saveIfAllowed { downloads.saveVersion(item, version.id, version.bytes) }

    private fun saveIfAllowed(save: suspend () -> Unit) {
        toSave.value = save
        if (outside.isAllowed) maySave(true)
    }

    fun maySave(isAllowed: Boolean) {
        val save = toSave.getAndUpdate { null } ?: return
        if (!isAllowed) return notices.tell(context.resources.getString(R.string.save_not_allowed))
        life.launch {
            try {
                save()
            } catch (error: IOException) {
                notices.tell(context.resources.explain(error))
            }
        }
    }

    fun copyLink(item: Entry) = life.launch {
        try {
            val link = api().get<PublicLink?>("items/${item.id}/link")
            if (link != null) copy(link.address) else notices.tell(context.resources.getString(R.string.link_none))
        } catch (error: IOException) {
            notices.tell(context.resources.explain(error))
        }
    }

    fun showOnMap(latitude: Double, longitude: Double) = try {
        val place = String.format(Locale.ROOT, "%.6f,%.6f", latitude, longitude)
        context.startActivity(
            Intent(Intent.ACTION_VIEW, "geo:$place?q=$place".toUri()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        )
    } catch (_: ActivityNotFoundException) {
        notices.tell(context.resources.getString(R.string.no_app_map))
    }

    fun copy(text: String) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(null, text))
        // Newer phones say it themselves.
        if (Build.VERSION.SDK_INT < 33) notices.tell(context.resources.getString(R.string.link_copied))
    }
}
