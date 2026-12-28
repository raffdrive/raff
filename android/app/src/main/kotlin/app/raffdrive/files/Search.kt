package app.raffdrive.files

import app.raffdrive.api.models.Found
import app.raffdrive.api.models.FoundInside
import app.raffdrive.api.models.Inside
import app.raffdrive.net.Api
import app.raffdrive.store.Entries
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.store.Listed
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What was found so far. */
data class Hits(
    val names: List<Line> = emptyList(),
    /** Files with these words inside, and what is written around them. */
    val inside: List<Pair<Line, List<String>>> = emptyList(),
    /** So many files are not read yet. */
    val unread: Long = 0,
    /** Nothing more comes, unless there is something unread. */
    val hasNames: Boolean = false,
    val hasInside: Boolean = false,
    val trouble: IOException? = null,
    val insideTrouble: Boolean = false
) {
    val isEmpty get() = names.isEmpty() && inside.isEmpty()
}

/** The same as they are now: somebody may do something with what they found. */
fun Files.live(hits: Hits): Flow<Hits> = live(hits.names + hits.inside.map { it.first }).map { lines ->
    val now = lines.associateBy { it.item.id }
    hits.copy(
        names = hits.names.mapNotNull { now[it.item.id] },
        inside = hits.inside.mapNotNull { (line, around) -> now[line.item.id]?.let { it to around } }
    )
}

/** Finds files by their name on this phone at once, and then everywhere and also by what is in them. */
class Search(
    private val entries: Entries,
    private val api: () -> Api,
    private val keep: suspend (List<Found>) -> Unit
) {
    /** Whoever comes back from a file sees the same again, at once. */
    @Volatile var last: Pair<String, Hits>? = null
        private set

    fun find(text: String): Flow<Hits> = channelFlow {
        val first = last?.takeIf { it.first == text }?.second ?: Hits(here(text), hasInside = !canBeInside(text))
        val now = MutableStateFlow(first)
        launch { now.collect { send(it) } }
        launch {
            try {
                val found = api().ask<List<Found>>("GET", "search", null, "text" to text)
                keep(found)
                val lines = found.map(::line)
                now.update { it.copy(names = together(it.names, lines), hasNames = true, trouble = null) }
            } catch (error: IOException) {
                now.update { it.copy(hasNames = true, trouble = error) }
            }
        }
        if (canBeInside(text)) launch { lookInside(text, now) }
    }.conflate().flowOn(Dispatchers.Default)

    fun remember(text: String, hits: Hits) {
        last = text to hits
    }

    fun forgetAll() {
        last = null
    }

    private suspend fun lookInside(text: String, now: MutableStateFlow<Hits>) {
        do {
            val unread = try {
                val found = api().ask<Inside>("GET", "search/inside", null, "text" to text)
                keep(found.files.map(::plain))
                val hits = found.files.map { line(plain(it)) to it.text }
                now.update {
                    // Whatever comes later stands at the end, so no line moves away from under a finger.
                    val places = it.inside.withIndex().associate { (place, hit) -> hit.first.item.id to place }
                    val sorted = hits.sortedBy { hit -> places[hit.first.item.id] ?: places.size }
                    it.copy(inside = sorted, unread = found.unread, hasInside = true, insideTrouble = false)
                }
                found.unread
            } catch (_: IOException) {
                now.update { it.copy(hasInside = true, insideTrouble = true) }
                0
            }
            // What is still being read shows by itself as soon as it can be found.
            delay(5000)
        } while (unread > 0)
    }

    private suspend fun here(text: String): List<Line> {
        val words = wordsOf(text)
        val longest = words.maxByOrNull { it.length } ?: return emptyList()
        val typed = longest.replace(Regex("[!%_]")) { "!${it.value}" }
        val found = entries.named(if (longest.length > 2) "%$typed%" else "$typed%", MOST)
            .filter { item -> words.all { fits(item.name, it) } }
        val folders = entries.these(found.mapNotNull { it.folder }.distinct()).associate { it.id to it.name }
        return found.map { Line(it, listed(it.id, it.folder?.let { id -> folders[id] })) }
    }

    companion object {
        private const val MOST = 50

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
