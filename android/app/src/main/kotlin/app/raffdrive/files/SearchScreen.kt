package app.raffdrive.files

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Narrow
import app.raffdrive.api.models.Offer
import app.raffdrive.raff
import app.raffdrive.store.Line
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.SearchBar
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.explain
import app.raffdrive.view.Marks
import java.io.IOException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.transformLatest

/** What the server said about a search, and for which one it said that. */
private data class About(val wanted: Wanted, val narrow: Narrow?, val offers: List<Offer>)

/** Finds while somebody types: first what this phone knows, then what the server knows. */
@OptIn(ExperimentalCoroutinesApi::class)
@Composable
fun SearchScreen(first: Wanted, open: (Place) -> Unit, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val search = raff.search
    val typed = rememberTextFieldState(first.text)
    var filters by rememberSaveable { mutableStateOf(first.filters) }
    val wanted by remember { derivedStateOf { Wanted(typed.text.trim().toString(), filters) } }
    var found by remember { mutableStateOf(search.last?.takeIf { it.first == wanted }) }
    val pages = remember { MutableStateFlow(1) }
    LaunchedEffect(Unit) {
        snapshotFlow { wanted }.transformLatest { now ->
            if (!now.isAsked) return@transformLatest emit(null)
            if (found != null) delay(150)
            pages.value = 1
            emitAll(search.find(now, pages).flatMapLatest { hits -> raff.files.live(hits).map { now to it } })
        }.collect { now ->
            // "Nothing" is only an answer when everything is known. Until then the last one stays.
            val isAnswer = now == null || !now.second.isEmpty || now.second.isWhole
            if (now != null) search.remember(now.first, now.second)
            if (isAnswer || found?.second?.isEmpty != false) found = now
        }
    }
    val about = aboutOf(wanted)

    fun change(to: Wanted) {
        if (to.text != wanted.text) typed.setTextAndPlaceCursorAtEnd(to.text)
        filters = to.filters
    }

    // Whoever comes back from a file wants to see what was found, not the keyboard.
    val focus = remember { FocusRequester() }
    var wasHere by rememberSaveable { mutableStateOf(first.isAsked) }
    LaunchedEffect(Unit) {
        if (!wasHere) focus.requestFocus()
        wasHere = true
    }
    val keyboard = LocalSoftwareKeyboardController.current
    val focused = LocalFocusManager.current
    val viewing by raff.viewing.collectAsStateWithLifecycle()
    // A file covers all of this, and the keyboard would cover the file.
    LaunchedEffect(viewing != null) { if (viewing != null) focused.clearFocus() }
    val hits = found?.second
    val names = hits?.names.orEmpty()
    val inside = remember(hits) {
        val ids = names.map { it.item.id }.toSet()
        hits?.inside.orEmpty().filter { it.line.item.id !in ids }
    }
    // They come last, so nothing moves them down.
    val similar = remember(hits) {
        val ids = (names + inside.map { it.line }).map { it.item.id }.toSet()
        hits?.takeIf { it.hasNames && it.hasInside }?.similar.orEmpty().filter { it.line.item.id !in ids }
    }
    val all = remember(names, inside, similar) { names + (inside + similar).map { it.line } }
    val marks = remember(hits) {
        (hits?.similar.orEmpty() + hits?.inside.orEmpty()).mapNotNull { hit ->
            Marks.of(hit)?.let {
                hit.line.item.id to
                    it
            }
        }.toMap()
    }
    val picked = remember { Picked() }
    val doing = doing(all, picked, {
        keyboard?.hide()
        open(it)
    }, marks)
    Column(Modifier.fillMaxSize()) {
        PickBar(picked, all, null) {
            val folder = wanted.filters[Wanted.FOLDER]
            val place = folder?.let { about?.nameOf(Wanted.FOLDER) ?: search.names[Wanted.FOLDER to it] }
            SearchBar(typed, focus, back, place?.let { stringResource(R.string.search_in, it) }) {
                SaveButton(wanted, about?.takeIf { it.wanted == wanted }?.narrow)
            }
        }
        LookingFor(wanted, found, names, inside to similar, doing, about, { pages.value += 1 }, ::change)
    }
}

private fun About.nameOf(filter: String) = narrow?.active?.find { it.filter.value == filter }?.label

/** Filters and offers for what somebody looks for. The last answer stays until the next one is there. */
@Composable
private fun aboutOf(wanted: Wanted): About? {
    val search = LocalContext.current.raff.search
    var about by remember { mutableStateOf<About?>(null) }
    LaunchedEffect(wanted) {
        if (about != null) delay(150)
        try {
            coroutineScope {
                val offers = async { if (wanted.text.isEmpty()) emptyList() else search.offers(wanted) }
                val narrow = search.narrow(wanted)
                about = About(wanted, narrow, offers.await())
            }
        } catch (_: IOException) {
            // Without it, the search only has no filters.
            about = About(wanted, null, emptyList())
        }
    }
    return about
}

/** Many folders with this name would hide the files below them. */
private const val FEW = 5

@Composable
private fun LookingFor(
    wanted: Wanted,
    found: Pair<Wanted, Hits>?,
    names: List<Line>,
    texts: Pair<List<Inner>, List<Inner>>,
    doing: Doing,
    about: About?,
    onMore: () -> Unit,
    change: (Wanted) -> Unit
) {
    val (inside, similar) = texts
    val list = rememberLazyListState()
    // Something else, another list. It begins at its top again.
    var shown by rememberSaveable { mutableStateOf(wanted.address()) }
    LaunchedEffect(found?.first) {
        val address = (found?.first ?: return@LaunchedEffect).address()
        if (address != shown) list.scrollToItem(0)
        shown = address
    }
    LazyColumn(Modifier.fillMaxSize().imePadding(), list, PaddingValues(top = 12.dp, bottom = 24.dp)) {
        item("filters") { FilterBar(wanted, about?.narrow, about == null, change) }
        if (found == null) {
            if (!wanted.isAsked) savedSearches(change)
            return@LazyColumn
        }
        val hits = found.second
        item("count") { CountLine(wanted, about, similar.isNotEmpty(), change) }
        val folders = names.filter { it.item.isFolder }
        val hasMany = folders.size > FEW + 1 && wanted.filters["type"] != "folder"
        part("folders", R.string.folders, if (hasMany) folders.take(FEW) else folders, doing)
        if (hasMany) {
            item("all folders") {
                Button(stringResource(R.string.all_folders), Modifier.padding(start = 4.dp), ButtonLook.Plain) {
                    change(wanted.with("type", "folder"))
                }
            }
        }
        part("files", R.string.files, names.filter { !it.item.isFolder }, doing)
        if (hits.hasMore) {
            item("more") { More(names.size, isLast = inside.isEmpty() && similar.isEmpty() && hits.isWhole, onMore) }
        }
        texts("inside", R.string.inside_files, inside, doing)
        texts("similar", R.string.similar, similar, doing)
        val isLooking = !hits.isWhole
        if (isLooking) {
            item("bones") { Skeleton { Column { repeat(if (hits.isEmpty) 8 else 2) { RowBones(it) } } } }
        } else if (hits.isEmpty) {
            item("nothing") { NothingFound(found.first, hits, about?.takeIf { it.wanted == found.first }, change) }
        }
        if (!isLooking && (hits.unread > 0 || hits.insideTrouble)) {
            item("note") { Box(Modifier.fillMaxWidth().padding(16.dp)) { Note(hits) } }
        }
    }
}

private fun LazyListScope.part(key: String, @StringRes name: Int, lines: List<Line>, doing: Doing) {
    if (lines.isEmpty()) return
    item(key) { Section(stringResource(name), Modifier.padding(horizontal = 16.dp)) }
    items(lines, { it.item.id }) { FileRow(it, null, doing, Modifier.animateItem()) }
}

private fun LazyListScope.texts(key: String, @StringRes name: Int, hits: List<Inner>, doing: Doing) {
    if (hits.isEmpty()) return
    item(key) { Section(stringResource(name), Modifier.padding(horizontal = 16.dp)) }
    items(hits, { it.line.item.id }) { FileRow(it.line, null, doing, Modifier.animateItem(), it.text) }
}

/** The end of a long list. If nothing stands below it, more comes by itself. */
@Composable
private fun More(known: Int, isLast: Boolean, onMore: () -> Unit) {
    if (isLast) {
        LaunchedEffect(known) { onMore() }
        Skeleton { Column { repeat(2) { RowBones(it) } } }
    } else {
        Button(stringResource(R.string.more_files), Modifier.padding(start = 4.dp), ButtonLook.Plain, onClick = onMore)
    }
}

/** One line that is always there, so what comes late moves nothing. */
@Composable
private fun CountLine(wanted: Wanted, about: About?, hasSimilar: Boolean, change: (Wanted) -> Unit) {
    val words = LocalWords.current
    val narrow = about?.narrow
    val offers = about?.offers.orEmpty()
    Box(Modifier.fillMaxWidth().padding(top = 8.dp).heightIn(min = 48.dp), Alignment.CenterStart) {
        if (wanted.text.isNotEmpty() && offers.isNotEmpty()) {
            val search = LocalContext.current.raff.search
            Offers(offers) { offer ->
                for (it in offer.filters) search.names[it.filter.value to it.value] = it.label
                change(Wanted(offer.text, wanted.filters + offer.filters.map { it.filter.value to it.value }))
            }
        } else if (narrow != null) {
            Row(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                val count = stringResource(R.string.found_count, words.count(narrow.count, narrow.isMore))
                val says = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
                if (narrow.count > 0) {
                    Text(count, says, Look.colours.mute, style = Look.body, maxLines = 1)
                } else if (hasSimilar) {
                    Text(stringResource(R.string.found_no_words), says, Look.colours.mute, style = Look.body)
                }
                // So much more is found without this folder.
                val all = narrow.active.find { it.filter.value == Wanted.FOLDER }?.without ?: 0
                if (all > narrow.count) {
                    val more = words.count(all - narrow.count, narrow.isMore)
                    Button(stringResource(R.string.found_elsewhere, more), look = ButtonLook.Plain) {
                        change(wanted.with(Wanted.FOLDER, null))
                    }
                }
            }
        }
    }
}

@Composable
private fun NothingFound(wanted: Wanted, hits: Hits, about: About?, change: (Wanted) -> Unit) {
    val text = wanted.text
    val trouble = hits.trouble
    if (trouble != null) return Nothing(LocalResources.current.explain(trouble), null, isTrouble = true)
    val narrow = about?.narrow
    // Never a dead end: what is there without one of the filters.
    val ways = narrow?.active.orEmpty().filter { it.without > 0 && (text.isNotEmpty() || wanted.filters.size > 1) }
    val isShort = Search.isShort(text)
    val title = when {
        Wanted.LIKE in wanted.filters && ways.isEmpty() -> stringResource(R.string.similar_none)
        text.isEmpty() || ways.isNotEmpty() -> stringResource(R.string.search_none_filters)
        isShort -> stringResource(R.string.search_none_short, text)
        hits.insideTrouble -> stringResource(R.string.search_none_name, text)
        else -> stringResource(R.string.search_none, text)
    }
    val hint = stringResource(R.string.search_short_text).takeIf { isShort && text.isNotEmpty() && ways.isEmpty() }
    Nothing(title, hint) {
        val words = LocalWords.current
        Column(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            for (way in ways) {
                val count = words.count(way.without, narrow?.isMore == true)
                Button(stringResource(R.string.search_without, way.label, count)) {
                    change(wanted.with(way.filter.value, null))
                }
            }
        }
    }
}

/** Why something may be missing. */
@Composable
private fun Note(hits: Hits) {
    if (hits.insideTrouble) {
        // Without a network, the line at the bottom says so already.
        if (hits.trouble == null) Trouble(stringResource(R.string.inside_trouble))
        return
    }
    val count = hits.unread.toInt()
    Text(pluralStringResource(R.plurals.inside_unread, count, count), color = Look.colours.mute, style = Look.body)
}
