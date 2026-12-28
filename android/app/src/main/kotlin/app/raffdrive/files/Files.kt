package app.raffdrive.files

import android.util.LruCache
import androidx.room3.withWriteTransaction
import app.raffdrive.api.models.Above
import app.raffdrive.api.models.Added
import app.raffdrive.api.models.Changes
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Found
import app.raffdrive.api.models.Item
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.NewFolder
import app.raffdrive.api.models.NewTag
import app.raffdrive.api.models.Tag
import app.raffdrive.api.models.TagName
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.net.json
import app.raffdrive.raff
import app.raffdrive.store.Entries
import app.raffdrive.store.Entry
import app.raffdrive.store.Known
import app.raffdrive.store.Line
import app.raffdrive.store.Listed
import app.raffdrive.store.Setting
import app.raffdrive.store.Store
import java.io.IOException
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onCompletion
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull

/** What a screen shows of a folder or a list. */
data class Listing(
    val lines: List<Line>,
    val level: Level,
    /** Nothing more of it is on its way. */
    val isWhole: Boolean,
    /** The folder, as a line of the one above. Lists and the top folder of a drive have none. */
    val itself: Entry? = null
)

/** What worked, and why something did not. */
class Changed(val done: List<Entry>, val trouble: IOException?)

/** The lists that are no folder. What belongs to them, only the server knows. */
enum class Lists(val id: String) {
    Shared("shared"),
    Recent("recent"),
    Starred("starred"),
    Links("links")
}

/** Everything with this tag is a list too. Its ID says where the server has it. */
fun withTag(tag: String) = "tags/$tag/items"

private fun isTag(id: String) = id.startsWith("tags/")

private fun isList(id: String) = isTag(id) || Lists.entries.any { it.id == id }

/**
 * Files and folders, as this phone knows them. Screens only look at what is here, so everything is
 * there at once and without a network. Behind them it asks the server what is new.
 */
class Files(
    private val store: Store,
    private val life: CoroutineScope,
    private val api: () -> Api,
    private val wasLoggedOut: suspend () -> Unit
) {
    private val entries = store.entries()
    private val settings = store.settings()

    /** Counts up whenever something in a folder or a list is different. */
    private val stamps = MutableStateFlow(mapOf<String, Long>())

    /** Says something whenever this phone learned something new. */
    val news: Flow<Map<String, Long>> = stamps

    /** What somebody did a moment ago, until the server says it too. Nothing means that it is gone. */
    private val soon = MutableStateFlow(mapOf<String, Entry?>())

    /** The last ones that somebody saw. They are there before the first frame. */
    private val shown = object : LruCache<String, Listing>(40_000) {
        override fun sizeOf(key: String, value: Listing) = value.lines.size + 100
    }
    private val onScreen = ConcurrentHashMap<String, Int>()
    private val loading = HashMap<String, Deferred<Unit>>()
    private val asking = Mutex()
    private val poke = Channel<Unit>(Channel.CONFLATED)
    private val offline = MutableStateFlow(false)
    val isOffline = offline.asStateFlow()

    /** So many news somebody has not seen yet. */
    private val new = MutableStateFlow(0)
    val unseen = new.asStateFlow()

    fun sawNews() {
        new.value = 0
    }

    /** My own drive and the shared ones. */
    val drives = settings.follow(DRIVES).distinctUntilChanged().map(::readDrives)
        .stateIn(life, SharingStarted.Eagerly, emptyList())

    /** The same for work that begins together with the app. Everybody has at least one, so nothing means offline. */
    suspend fun drivesOnceKnown(): List<Drive> {
        if (settings.get(DRIVES) == null) {
            try {
                loadDrives()
            } catch (_: IOException) {
            }
        }
        return readDrives(settings.get(DRIVES))
    }

    /** My own words for files, by name. Nothing as long as this phone never asked. */
    val tags = settings.follow(TAGS).distinctUntilChanged().map { it?.let { json.decodeFromString<List<Tag>>(it) } }
        .stateIn(life, SharingStarted.Eagerly, null)

    suspend fun loadTags() = settings.set(Setting(TAGS, json.encodeToString(api().get<List<Tag>>("tags"))))

    /** The ID of the new one, or of the one that has this name already. */
    suspend fun addTag(name: String): String {
        val id = api().post<NewTag, _>("tags", TagName(name)).id
        loadTags()
        return id
    }

    suspend fun renameTag(id: String, name: String) {
        api().run { ask<Unit>("PATCH", "tags/$id", say(TagName(name))) }
        loadTags()
    }

    suspend fun removeTag(id: String) {
        api().delete<Unit>("tags/$id")
        store.withWriteTransaction {
            entries.clearList(withTag(id))
            entries.forgetKnown(withTag(id))
        }
        loadTags()
    }

    private fun readDrives(known: String?): List<Drive> = known?.let(json::decodeFromString) ?: emptyList()

    /** What is known without looking anywhere. */
    fun shown(id: String): Listing? = shown[id]

    /** A folder or a list, now and whenever something in it changes. Nothing as long as this phone never saw it. */
    fun folder(id: String): Flow<Listing?> = follow(id) { if (isList(id)) readList(id, it) else read(id, it) }

    fun list(which: Lists) = folder(which.id)

    /** One file. Nothing means that it is gone. */
    fun item(id: String): Flow<Entry?> = combine(stamps, soon) { _, soon ->
        if (id in soon) soon[id] else entries.these(listOf(id)).firstOrNull()
    }.distinctUntilChanged().flowOn(Dispatchers.Default)

    /** What this phone knows of a folder or a list right now. */
    suspend fun asItIs(id: String) = if (isList(id)) readList(id, soon.value) else read(id, soon.value)

    @OptIn(ExperimentalCoroutinesApi::class)
    private fun follow(id: String, read: suspend (Map<String, Entry?>) -> Listing?): Flow<Listing?> =
        combine(stamps.map { it[id] }.distinctUntilChanged(), soon) { _, soon -> soon }
            .conflate()
            .transformLatest { soon ->
                // The first screen of a long list comes alone, so it is there quickly.
                if (shown[id] == null && soon.isEmpty()) beginning(id)?.let { emit(it) }
                emit(read(soon))
            }
            .onEach { if (it != null) shown.put(id, it) else shown.remove(id) }
            .distinctUntilChanged()
            .onStart { onScreen.merge(id, 1, Int::plus) }
            .onCompletion { onScreen.computeIfPresent(id) { _, count -> (count - 1).takeIf { it > 0 } } }
            .flowOn(Dispatchers.Default)

    private suspend fun beginning(id: String): Listing? {
        val known = entries.known(id) ?: return null
        val some = entries.inFolder(id, SCREEN)
        return if (some.size <
            SCREEN
        ) {
            null
        } else {
            Listing(some.map(::Line), known.level, false, entries.these(listOf(id)).firstOrNull())
        }
    }

    private suspend fun read(id: String, soon: Map<String, Entry?>): Listing? {
        val known = entries.known(id) ?: return null
        var items = entries.inFolder(id, Int.MAX_VALUE)
        if (soon.isNotEmpty()) {
            val new = soon.values.filter { it?.folder == id }.filterNotNull()
            items = (items.filter { it.id !in soon } + new).sortedWith(byName)
        }
        val itself = entries.these(listOf(id)).firstOrNull()
        return Listing(items.map(::Line), known.level, known.isWhole, itself)
    }

    private suspend fun readList(id: String, soon: Map<String, Entry?>): Listing? {
        entries.known(id) ?: return null
        val all = entries.inList(id).mapNotNull { line ->
            if (line.item.id in soon) soon[line.item.id]?.let { line.copy(item = it) } else line
        }
        // What somebody takes out of it goes at once.
        val lines = when {
            id == Lists.Starred.id -> all.filter { it.item.isStarred }

            isTag(id) -> all.filter { line ->
                line.item.tagIds.any { withTag(it) == id }
            }.sortedWith(compareBy(byName) { it.item })

            else -> all
        }
        return Listing(lines, Level.view, true)
    }

    /** So a folder is there before its screen is. */
    suspend fun warm(id: String) {
        if (shown[id] == null) (beginning(id) ?: read(id, soon.value))?.let { shown.put(id, it) }
    }

    /** Somebody looks at this folder. The server is only asked if this phone does not know it well. */
    suspend fun open(id: String) {
        val known = entries.known(id)
        val isGood = known != null && known.isWhole && known.askedAt > System.currentTimeMillis() - GOOD_FOR
        if (!isGood) load(id)
    }

    /** Folders that somebody could open next. A long one comes only in part. */
    suspend fun prepare(ids: List<String>) {
        for (id in ids) if (entries.known(id) == null) once(id) { fetch(id, isOnlyBeginning = true) }
    }

    suspend fun load(id: String) = once(id) { if (isList(id)) fetchList(id) else fetch(id) }

    suspend fun load(which: Lists) = load(which.id)

    private suspend fun fetchList(id: String) {
        val found = api().list(id)
        val lines = found.mapIndexed { position, it ->
            Listed(
                id,
                position,
                it.id,
                it.folder?.name,
                it.sharedBy,
                it.openedAt?.let(::millis),
                it.link?.hasPassword == true,
                it.link?.expiresAt?.let(::millis),
                it.link?.opened ?: 0
            )
        }
        store.withWriteTransaction {
            entries.save(found.map(::entry))
            entries.clearList(id)
            entries.saveLines(lines)
            entries.save(Known(id, Level.view, true, System.currentTimeMillis()))
        }
        touch(setOf(id))
    }

    /**
     * What somebody does shows at once, and then the server hears of it. What it refuses goes back to
     * how it was. `now` is how it will be, and nothing means that it is gone.
     */
    suspend fun change(items: List<Entry>, now: (Entry) -> Entry?, send: suspend (Entry) -> Unit): Changed {
        // How much is in a folder is only of interest on the page about storage.
        val next = items.associate { item -> item.id to now(item)?.let { if (it.isFolder) it.copy(bytes = 0) else it } }
        soon.update { it + next }
        val failed: Map<String, IOException>
        try {
            failed = each(items, send)
            // Somebody may have done something else with it meanwhile. That is newer.
            val done = items.map { it.id }.filter { it !in failed && soon.value[it] === next[it] }
            val (gone, new) = done.partition { next[it] == null }
            asking.withLock {
                store.withWriteTransaction {
                    entries.save(new.mapNotNull(next::get))
                    gone.forEach { forgetBelow(it) }
                }
            }
            touch((items + next.values).mapNotNull { it?.folder }.toSet() + lists())
        } finally {
            // Somebody may have done something else with it meanwhile. That stays.
            soon.update { all -> all.filterNot { (id, entry) -> id in next && entry === next[id] } }
        }
        inBackground { askNow() }
        return Changed(items.filter { it.id !in failed }, failed.values.firstOrNull())
    }

    /** Does this for all of them, some at the same time. Those that did not work come back. */
    suspend fun each(items: List<Entry>, send: suspend (Entry) -> Unit): Map<String, IOException> {
        val failed = ConcurrentHashMap<String, IOException>()
        val turns = Semaphore(TOGETHER)
        coroutineScope {
            for (it in items) {
                launch {
                    try {
                        turns.withPermit { send(it) }
                    } catch (error: IOException) {
                        failed[it.id] = error
                    }
                }
            }
        }
        return failed
    }

    /** These files and folders as they are now, in this order. */
    fun following(ids: List<String>): Flow<List<Line>> = combine(stamps, soon) { _, soon ->
        val known = these(ids).associateBy { it.id }
        ids.mapNotNull { if (it in soon) soon[it] else known[it] }.map(::Line)
    }.conflate().distinctUntilChanged().flowOn(Dispatchers.Default)

    /** These lines as they are now, for a list that nobody asks again. What is gone is missing. */
    fun live(lines: List<Line>): Flow<List<Line>> = combine(stamps, soon) { _, soon ->
        val known = these(lines.map { it.item.id }).associateBy { it.id }
        lines.mapNotNull { line ->
            val id = line.item.id
            (if (id in soon) soon[id] else known[id])?.let { line.copy(item = it) }
        }
    }.conflate().distinctUntilChanged().flowOn(Dispatchers.Default)

    /** As this phone knows them. */
    suspend fun these(ids: List<String>) = ids.chunked(Entries.MANY).flatMap { entries.these(it) }

    /** Everything in a folder and below it, each with the way to it: `Day 1/Morning`. What is not known yet, it asks. */
    suspend fun below(folder: String, mayAsk: Boolean = true): List<Pair<String, Entry>> {
        val all = ArrayList<Pair<String, Entry>>()
        val turns = Semaphore(TOGETHER)
        var level = listOf("" to folder)
        while (level.isNotEmpty()) {
            coroutineScope {
                for ((_, id) in level) launch { if (mayAsk && !isKnown(id)) turns.withPermit { load(id) } }
            }
            val here = level.flatMap { (way, id) -> entries.inFolder(id, Int.MAX_VALUE).map { way to it } }
            all += here
            level = here.filter { (_, it) -> it.isFolder }
                .map { (way, it) -> (if (way.isEmpty()) it.name else "$way/${it.name}") to it.id }
        }
        return all
    }

    /** All of it, and nobody said that it is old. */
    suspend fun isKnown(id: String) = entries.known(id)?.let { it.isWhole && it.askedAt > 0 } == true

    /** The folders from the top of a drive down to this one, as far as this phone knows them. My own top has no name. */
    suspend fun wayTo(folder: String?): List<Pair<String, String>> {
        val way = ArrayDeque<Pair<String, String>>()
        val drives = drivesOnceKnown()
        var id = folder
        while (id != null && way.size < DEEPEST) {
            val drive = drives.find { it.folder == id }
            if (drive != null) {
                way.addFirst(id to drive.name)
                break
            }
            val entry = entries.these(listOf(id)).firstOrNull() ?: break
            way.addFirst(id to entry.name)
            id = entry.folder
        }
        return way
    }

    /** Where it is, in words. The folders that this phone does not know, the server does. */
    suspend fun placeOf(item: Entry, myFiles: String, shared: String): String {
        var way = wayTo(item.folder)
        val drives = drivesOnceKnown()
        fun drive() = drives.find { it.folder == way.firstOrNull()?.first }
        var isWhole = item.folder == null || drive() != null
        if (!isWhole) {
            quietly { way = api().folder(item.folder!!, null, 1).way.map { it.id to it.name }.also { isWhole = true } }
        }
        val top = drive()
        // Whoever got a folder from somebody else does not see what is above it.
        val first = if (top != null) top.name.ifEmpty { myFiles } else shared.takeIf { isWhole }
        return (listOfNotNull(first) + way.drop(if (top == null) 0 else 1).map { it.second }).joinToString(" / ")
    }

    /** Files that somebody found. The next time they are here already. */
    suspend fun keep(found: List<Found>) = entries.save(found.map(::entry))

    /** For the list of what was opened last. Nothing depends on it. */
    fun wasOpened(id: String) = inBackground {
        api().ask<Unit>("PUT", "items/$id/opened")
        load(Lists.Recent)
    }

    suspend fun loadDrives() = settings.set(Setting(DRIVES, json.encodeToString(api().drives())))

    /** The ID of the new one. */
    suspend fun addFolder(folder: String, name: String): String {
        val new: Added = api().post("folders/$folder/folders", NewFolder(name))
        askNow()
        return new.id
    }

    /** Two screens that want the same ask once. It goes on when somebody leaves the screen. */
    private suspend fun once(id: String, load: suspend () -> Unit) {
        val job = synchronized(loading) {
            loading[id]?.takeIf { it.isActive } ?: life.async { load() }.also { loading[id] = it }
        }
        try {
            job.await()
        } finally {
            synchronized(loading) { if (loading[id] === job && job.isCompleted) loading.remove(id) }
        }
    }

    private suspend fun fetch(id: String, isOnlyBeginning: Boolean = false) {
        val before = settings.get(PLACE)
        val wasWhole = entries.known(id)?.isWhole == true
        val seen = HashSet<String>()
        var begin: String? = null
        var after: String? = null
        do {
            val part = try {
                api().folder(id, after, if (after == null) FIRST else MORE)
            } catch (error: Refused) {
                if (error.status in GONE) forget(setOf(id))
                throw error
            }
            if (begin == null) {
                begin = part.changes
                // The first folder on this phone: from here on it wants to know what changes.
                if (settings.get(PLACE) == null) settings.set(Setting(PLACE, begin))
            }
            after = part.next
            seen += part.items.map { it.id }
            val now = if (after == null) System.currentTimeMillis() else 0
            store.withWriteTransaction {
                entries.save(part.items.map { entry(it, id, part.drive, part.level) })
                part.itself?.let { entries.save(listOf(entry(it))) }
                if (after == null) entries.idsIn(id).filter { it !in seen }.forEach { forgetBelow(it) }
                entries.save(Known(id, part.level, after == null || wasWhole, now))
            }
            touch(setOf(id))
        } while (after != null && !isOnlyBeginning)
        // Something changed while the parts came. Some of them can be older than that.
        if (settings.get(PLACE) != (before ?: begin)) asking.withLock { catchUp(begin, false) }
    }

    /** As long as somebody looks at the app. What others change shows by itself. */
    suspend fun follow() {
        var misses = 0
        inBackground { loadDrives() }
        inBackground { loadTags() }
        while (true) {
            try {
                askNow()
                misses = 0
                offline.value = false
                if (tags.value == null) inBackground { loadTags() }
                entries.anOldFolder()?.let { load(it) }
                Lists.entries.find { entries.known(it.id) == null }?.let { load(it) }
            } catch (error: Refused) {
                if (error.status == 401) wasLoggedOut()
                offline.value = false
            } catch (_: IOException) {
                // One lost question happens to everybody, and nobody needs to read about it.
                misses += 1
                offline.value = misses > 1
            }
            withTimeoutOrNull(PAUSE) { poke.receive() }
        }
    }

    /** The network came or went: do not wait for the next turn. */
    fun lookAgain() {
        poke.trySend(Unit)
    }

    /** Asks right now, for example after we changed something ourselves. */
    suspend fun askNow() = asking.withLock { catchUp(settings.get(PLACE), true) }

    private suspend fun catchUp(from: String?, isNewPlace: Boolean) {
        var place = from
        do {
            val news = api().changes(place)
            place = news.next
            new.value = news.unseen.toInt()
            take(news, if (isNewPlace) news.next else null)
        } while (news.hasMore)
    }

    private suspend fun take(news: Changes, place: String?) {
        val ids = news.changes.map { it.item }.distinct()
        val now = news.items.map(::entry)
        val here = now.map { it.id }.toSet()
        val before = these(ids)
        val levels = before.associate { it.id to it.level }
        store.withWriteTransaction {
            if (news.startAgain) entries.makeAllOld()
            for (id in ids) if (id !in here) forgetBelow(id)
            entries.save(now)
            for (it in now) {
                if (it.isFolder && levels[it.id] != null &&
                    levels[it.id] != it.level
                ) {
                    entries.makeOld(it.id)
                }
            }
            if (place != null) settings.set(Setting(PLACE, place))
        }
        if (ids.isNotEmpty()) touch((before + now).mapNotNull { it.folder }.toSet() + lists())
        if (ids.isNotEmpty() || news.startAgain) askAgain(news.startAgain)
    }

    /** What only the server can say: which files belong to a list, and how full a drive is. */
    private fun askAgain(alsoFolders: Boolean) {
        for (id in onScreen.keys) {
            if (isList(id) || alsoFolders) inBackground { load(id) }
        }
        inBackground { loadDrives() }
    }

    /** Nobody waits for this. If it does not work, the next time is soon. */
    fun inBackground(work: suspend () -> Unit) = life.async {
        try {
            work()
        } catch (_: IOException) {
        }
    }

    private suspend fun forget(ids: Set<String>) {
        val folders = entries.these(ids.toList()).mapNotNull { it.folder }
        store.withWriteTransaction { ids.forEach { forgetBelow(it) } }
        touch(ids + folders + lists())
    }

    private suspend fun forgetBelow(id: String) {
        entries.forgetKnown(id)
        entries.forgetItems(id)
    }

    /** Somebody logged out. The next person must not see any of this. */
    suspend fun forgetAll() {
        sawNews()
        synchronized(loading) { loading.values.toList() }.forEach { it.cancelAndJoin() }
        store.withWriteTransaction {
            entries.forgetAllItems()
            entries.forgetAllKnown()
            entries.forgetAllLists()
            settings.forget(PLACE)
            settings.forget(DRIVES)
            settings.forget(TAGS)
        }
        shown.evictAll()
        stamps.value = emptyMap()
    }

    /** Every list that somebody could look at. */
    private fun lists() = Lists.entries.map { it.id } + onScreen.keys.filter(::isTag)

    private fun touch(ids: Set<String>) = stamps.update { it + ids.associateWith { id -> (it[id] ?: 0) + 1 } }

    companion object {
        private const val PLACE = "place"
        private const val DRIVES = "drives"
        private const val TAGS = "tags"

        /** More than fits on any screen. */
        private const val SCREEN = 100
        private const val FIRST = 200
        private const val MORE = 1000
        private const val PAUSE = 3000L

        /** So many questions at the same time. */
        private const val TOGETHER = 6

        /** The server has no more folders inside each other. */
        private const val DEEPEST = 100
        private const val GOOD_FOR = 60 * 60 * 1000L
        private val GONE = setOf(403, 404)

        val byName = compareBy<Entry>({ !it.isFolder }, { it.place })
    }
}

fun millis(date: String) = Instant.parse(date).toEpochMilli()

private fun entry(it: Item, folder: String, drive: String, level: Level) = Entry(
    it.id, it.name, placeOf(it.name), it.isFolder, folder, drive, level, it.bytes, millis(it.changedAt), it.changedBy,
    it.version, it.fileKind, it.scan, it.hasSmall, it.hasLarge, it.hasLink, it.isStarred, it.sharedWith,
    it.tags.joinToString(" ")
)

fun entry(it: Found) = Entry(
    it.id, it.name, placeOf(it.name), it.isFolder, it.folder?.let(Above::id), it.drive, it.level, it.bytes,
    millis(it.changedAt), it.changedBy, it.version, it.fileKind, it.scan, it.hasSmall, it.hasLarge, it.hasLink,
    it.isStarred, it.sharedWith, it.tags.joinToString(" ")
)
