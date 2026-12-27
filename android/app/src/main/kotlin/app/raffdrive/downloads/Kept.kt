package app.raffdrive.downloads

import app.raffdrive.api.models.Scan
import app.raffdrive.files.Copies
import app.raffdrive.files.Files
import app.raffdrive.store.Entries
import app.raffdrive.store.Entry
import app.raffdrive.store.KeptItem
import app.raffdrive.store.Store
import java.io.IOException
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** What stays on this phone. */
data class Stays(
    /** What somebody chose, the newest first. */
    val chosen: List<String> = emptyList(),
    /** Those and everything in them that is here, for the marks in lists. */
    val here: Set<String> = emptySet(),
    val files: Int = 0,
    val bytes: Long = 0,
    /** So many are not here yet. */
    val missing: Int = 0
)

/**
 * Files and folders that open without a network, because somebody wants that. Whatever changes on the
 * server also changes here, and what is new in such a folder comes by itself.
 */
class Kept(
    store: Store,
    private val files: Files,
    private val copies: Copies,
    private val downloads: Downloads,
    /** Something large that nobody asked for waits until it costs nothing. */
    private val isCheap: () -> Boolean,
    private val onAny: (Boolean) -> Unit
) {
    private val chosen = store.kept()
    private val stays = MutableStateFlow(Stays())
    val now: StateFlow<Stays> = stays.asStateFlow()
    private val turn = Mutex()

    /** What came to nothing once does not begin again at once, only because something else changed. */
    private val tried = HashSet<String?>()

    /** As long as the app lives and somebody is logged in. */
    @OptIn(FlowPreview::class)
    suspend fun follow() = combine(files.news, downloads.news) { a, b -> a to b }.debounce(PAUSE).collect { sync() }

    suspend fun keep(items: List<Entry>) {
        chosen.add(items.map { KeptItem(it.id) })
        onAny(true)
        sync(isAsked = true)
    }

    suspend fun leave(items: List<Entry>) {
        for (some in items.chunked(Entries.MANY)) chosen.remove(some.map { it.id })
        sync()
        onAny(now.value.chosen.isNotEmpty())
    }

    /** Somebody does not want to wait for what is still missing. What is whole stays. */
    suspend fun stop() {
        val (all, _) = turn.withLock { look() }
        val unfinished = all.filter { (_, below) -> below.any { !it.isFolder && !copies.isKept(it) } }
        for (some in unfinished.keys.chunked(Entries.MANY)) chosen.remove(some.map { it.id })
        downloads.stopKeeping()
        sync()
    }

    /** Now and then, also while nobody looks: with everything that did not work before. */
    suspend fun renew() {
        turn.withLock { tried.clear() }
        sync()
        downloads.finish()
    }

    /** Looks what should be here, brings what is missing, and forgets what nobody wants any more. */
    suspend fun sync(isAsked: Boolean = false) = turn.withLock {
        val (all, isSure) = look()
        val wanted = all.values.flatten().filter { !it.isFolder }.distinctBy { it.id }
        if (isSure) copies.keepOnly(wanted)
        val missing = wanted.filter { !copies.isKept(it) }
        if (isAsked) tried.clear()
        val coming = missing.filter { it.version !in tried }
        if (coming.isNotEmpty() && (isAsked || coming.sumOf { it.bytes } < LITTLE || isCheap())) {
            coming.mapTo(tried) { it.version }
            downloads.keep(coming, isAsked)
        }
        val absent = missing.mapTo(HashSet()) { it.id }
        val below = all.values.flatten().mapTo(HashSet()) { it.id }
        stays.value = Stays(
            all.keys.map { it.id },
            below - absent,
            wanted.size - missing.size,
            wanted.sumOf { if (it.id in absent) 0 else it.bytes },
            missing.size
        )
    }

    /** What somebody chose, each with everything below it, and whether that is all for sure. */
    private suspend fun look(): Pair<Map<Entry, List<Entry>>, Boolean> {
        val ids = chosen.all()
        val known = files.these(ids).associateBy { it.id }
        // Deleted, or not shared any more.
        val gone = ids - known.keys
        for (some in gone.chunked(Entries.MANY)) chosen.remove(some)
        var isSure = true
        val all = ids.mapNotNull(known::get).associateWith { item ->
            if (!item.isFolder) return@associateWith listOf(item)
            val below = try {
                files.below(item.id)
            } catch (_: IOException) {
                isSure = false
                files.below(item.id, mayAsk = false)
            }
            // A virus stays where it is.
            listOf(item) + below.map { (_, it) -> it }.filter { it.scan != Scan.infected }
        }
        return all to isSure
    }

    suspend fun forgetAll() {
        chosen.clear()
        stays.value = Stays()
        onAny(false)
    }

    private companion object {
        /** Many small changes are one piece of work. */
        const val PAUSE = 1500L
        const val LITTLE = 20_000_000L
    }
}
