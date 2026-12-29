package app.raffdrive.files

import app.raffdrive.api.models.Found
import app.raffdrive.api.models.FoundInside
import app.raffdrive.api.models.Inside
import app.raffdrive.api.models.Narrow
import app.raffdrive.api.models.Offer
import app.raffdrive.net.Api
import app.raffdrive.store.Entries
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.store.Listed
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A file with the words inside, and what is written around them. Every second piece is one of them. */
data class Inner(val line: Line, val text: List<String>, val page: Int? = null)

/** What was found so far. */
data class Hits(
    val names: List<Line> = emptyList(),
    val inside: List<Inner> = emptyList(),
    /** What is about the same. Some of them can stand above already. */
    val similar: List<Inner> = emptyList(),
    /** So many files are not read yet. */
    val unread: Long = 0,
    /** Nothing more comes, unless there is something unread. */
    val hasNames: Boolean = false,
    val hasInside: Boolean = false,
    val hasSimilar: Boolean = false,
    /** The server found more names than it sent. */
    val hasMore: Boolean = false,
    /** So many pages of names came. */
    val pages: Int = 0,
    /** Others have the words inside too, but these are the best ones. */
    val hasMoreInside: Boolean = false,
    val trouble: IOException? = null,
    val insideTrouble: Boolean = false
) {
    val isEmpty get() = names.isEmpty() && inside.isEmpty() && similar.isEmpty()
    val isWhole get() = hasNames && hasInside && hasSimilar

    /** The same, but it is asked for again. What did not answer is not known yet. */
    fun again(isLike: Boolean) = copy(
        hasNames = hasNames && (isLike || trouble == null),
        hasInside = hasInside && !insideTrouble,
        hasSimilar = hasSimilar && (!isLike || trouble == null),
        pages = 0,
        trouble = null,
        insideTrouble = false
    )
}

/** The same as they are now: somebody may do something with what they found. */
fun Files.live(hits: Hits): Flow<Hits> {
    val all = hits.names + (hits.inside + hits.similar).map { it.line }
    return live(all.distinctBy { it.item.id }).map { lines ->
        val now = lines.associateBy { it.item.id }
        fun these(old: List<Inner>) = old.mapNotNull { hit -> now[hit.line.item.id]?.let { hit.copy(line = it) } }
        hits.copy(
            names = hits.names.mapNotNull { now[it.item.id] },
            inside = these(hits.inside),
            similar = these(hits.similar)
        )
    }
}

/** Finds files by their name on this phone at once, and then everywhere and also by what is in them. */
class Search(
    private val entries: Entries,
    private val api: () -> Api,
    private val keep: suspend (List<Found>) -> Unit
) {
    /** Whoever comes back from a file sees the same again, at once. */
    @Volatile var last: Pair<Wanted, Hits>? = null
        private set

    /** How a filter was called where somebody chose it, until the server says it. */
    val names = ConcurrentHashMap<Pair<String, String>, String>()

    /** `pages`: so many of them somebody wants to see by now. */
    fun find(wanted: Wanted, pages: Flow<Int> = flowOf(1)): Flow<Hits> = channelFlow {
        val isLike = Wanted.LIKE in wanted.filters
        val looksInside = !isLike && canBeInside(wanted.text)
        // Whoever puts words in quotes means exactly these.
        val looksAround = isLike || (looksInside && wanted.text.none { it in QUOTES })
        val first = last?.takeIf { it.first == wanted }?.second?.again(isLike)
            ?: Hits(here(wanted), hasNames = isLike, hasInside = !looksInside, hasSimilar = !looksAround)
        val now = MutableStateFlow(first)
        launch { now.collect { send(it) } }
        if (!isLike) {
            launch {
                var known = 0
                pages.collect { wantedPages ->
                    while (known < wantedPages && nextNames(wanted, known, now)) known += 1
                }
            }
        }
        if (looksInside) {
            launch {
                follow("search/inside", wanted, { found ->
                    now.update {
                        val inside = inOrder(it.inside, found)
                        it.copy(
                            inside = inside,
                            unread = found.unread,
                            hasInside = true,
                            hasMoreInside = found.hasMore
                        )
                    }
                }) { now.update { it.copy(hasInside = true, insideTrouble = true) } }
            }
        }
        if (looksAround) {
            launch {
                follow("search/similar", wanted, { found ->
                    now.update {
                        val unread = if (isLike) found.unread else it.unread
                        it.copy(similar = inOrder(it.similar, found), unread = unread, hasSimilar = true)
                    }
                }) { error ->
                    // Next to files with these words, nobody misses it.
                    now.update { it.copy(hasSimilar = true, trouble = if (isLike) error else it.trouble) }
                }
            }
        }
    }.conflate().flowOn(Dispatchers.Default)

    fun remember(wanted: Wanted, hits: Hits) {
        last = wanted to hits
    }

    /** Which filters there are, and how much each of them leaves. */
    suspend fun narrow(wanted: Wanted): Narrow {
        val narrow: Narrow = api().ask("GET", "search/filters", null, *wanted.question())
        for (it in narrow.active) names[it.filter.value to it.value] = it.label
        return narrow
    }

    /** Filters that the typed words could also mean. */
    suspend fun offers(wanted: Wanted): List<Offer> =
        api().ask("GET", "search/offers", null, *wanted.question())

    fun forgetAll() {
        last = null
        names.clear()
    }

    /** Whether there is something after it. */
    private suspend fun nextNames(wanted: Wanted, page: Int, now: MutableStateFlow<Hits>): Boolean = try {
        val skip = "$page".takeIf { page > 0 }?.let { "${page * PAGE}" }
        val found = api().ask<List<Found>>("GET", "search", null, *wanted.question("skip" to skip))
        keep(found)
        val lines = found.map(::line)
        val hasMore = found.size == PAGE
        now.update {
            it.copy(
                names = together(it.names, lines),
                hasNames = true,
                hasMore = hasMore,
                pages = page + 1,
                trouble = null
            )
        }
        hasMore
    } catch (error: IOException) {
        now.update { it.copy(hasNames = true, trouble = error) }
        false
    }

    /** Tells what it finds, or once that the server does not answer. */
    private suspend fun follow(path: String, wanted: Wanted, tell: (Inside) -> Unit, fail: (IOException) -> Unit) {
        var known: Inside? = null
        do {
            try {
                val found = api().ask<Inside>("GET", path, null, *wanted.question())
                keep(found.files.map(::plain))
                tell(found)
                known = found
            } catch (error: IOException) {
                // What it said before is still good, and it is asked again anyway.
                if (known == null) return fail(error)
            }
            // What is still being read shows by itself as soon as it can be found.
            delay(5000)
        } while (known.unread > 0)
    }

    /** Whatever comes later stands at the end, so no line moves away from under a finger. */
    private fun inOrder(before: List<Inner>, found: Inside): List<Inner> {
        val places = before.withIndex().associate { (place, hit) -> hit.line.item.id to place }
        val hits = found.files.map { Inner(line(plain(it)), it.text, it.page) }
        return hits.sortedBy { hit -> places[hit.line.item.id] ?: places.size }
    }

    /** The phone knows names, and in which folder something is. All other filters are for the server. */
    private suspend fun here(wanted: Wanted): List<Line> {
        if (wanted.filters.keys.any { it != Wanted.FOLDER }) return emptyList()
        val words = wordsOf(wanted.text)
        val longest = words.maxByOrNull { it.length } ?: return emptyList()
        val typed = longest.replace(Regex("[!%_]")) { "!${it.value}" }
        val found = entries.named(if (longest.length > 2) "%$typed%" else "$typed%", MOST)
            .filter { item -> words.all { fits(item.name, it) } }
            .let { items -> wanted.filters[Wanted.FOLDER]?.let { below(it, items) } ?: items }
        val folders = entries.these(found.mapNotNull { it.folder }.distinct()).associate { it.id to it.name }
        return found.map { Line(it, listed(it.id, it.folder?.let { id -> folders[id] })) }
    }

    private suspend fun below(folder: String, items: List<Entry>): List<Entry> {
        val above = HashMap<String, String?>()
        var next = items.mapNotNull { it.folder }.toSet()
        while (next.isNotEmpty()) {
            val found = entries.these(next.toList())
            found.associateTo(above) { it.id to it.folder }
            next = found.mapNotNull { it.folder }.filter { it !in above }.toSet()
        }
        return items.filter { item -> generateSequence(item.folder) { above[it] }.contains(folder) }
    }

    companion object {
        private const val MOST = 50
        private const val QUOTES = "\"“”„«»"

        /** As many names as the server sends at once. */
        const val PAGE = 100

        fun wordsOf(text: String) = text.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }

        private fun letters(word: String) = word.codePointCount(0, word.length)

        /** With less than three letters, a word has to be at the beginning. The same as on the server. */
        fun isShort(text: String) = wordsOf(text).none { letters(it) > 2 }

        private fun fits(name: String, word: String) =
            if (letters(word) > 2) name.contains(word, true) else name.startsWith(word, true)

        /** One letter is in every file, but in Chinese it is a whole word. */
        fun canBeInside(text: String) = letters(text) > 1 || text.any { it.code > 127 }

        /** What is there already keeps its place. The server knows better what it is called now. */
        fun together(here: List<Line>, found: List<Line>): List<Line> {
            val new = found.associateBy { it.item.id }
            val old = here.map { it.item.id }.toSet()
            return here.map { new[it.item.id] ?: it } + found.filter { it.item.id !in old }
        }

        private fun listed(id: String, folder: String?) = Listed("search", 0, id, folder, null, null, false, null)

        private fun line(it: Found): Line {
            val item: Entry = entry(it)
            return Line(item, listed(item.id, it.folder?.name))
        }

        private fun plain(it: FoundInside) = Found(
            bytes = it.bytes, changedAt = it.changedAt, changedBy = it.changedBy, fileKind = it.fileKind,
            hasLarge = it.hasLarge, hasLink = it.hasLink, hasSmall = it.hasSmall, id = it.id, isFolder = it.isFolder,
            isStarred = it.isStarred, name = it.name, scan = it.scan, sharedWith = it.sharedWith,
            tags = it.tags, version = it.version, drive = it.drive, folder = it.folder,
            level = it.level, link = it.link, openedAt = it.openedAt, sharedBy = it.sharedBy
        )
    }
}
