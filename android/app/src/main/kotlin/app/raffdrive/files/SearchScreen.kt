package app.raffdrive.files

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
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
import app.raffdrive.ui.SearchBar
import app.raffdrive.ui.Skeleton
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
data class About(
    val wanted: Wanted,
    val narrow: Narrow?,
    val offers: List<Offer> = emptyList(),
    val trouble: IOException? = null
)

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
    // Counts how often somebody wanted to try it again.
    var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        snapshotFlow { wanted to tries }.transformLatest { (now) ->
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
    val about = aboutOf(wanted, tries)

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
        LookingFor(wanted, found, names, inside to similar, doing, about, {
            pages.value += 1
        }, { tries += 1 }, ::change)
    }
}

private fun About.nameOf(filter: String) = narrow?.active?.find { it.filter.value == filter }?.label

/** Filters and offers for what somebody looks for. The last answer stays until the next one is there. */
@Composable
private fun aboutOf(wanted: Wanted, tries: Int): About? {
    val search = LocalContext.current.raff.search
    var about by remember { mutableStateOf<About?>(null) }
    LaunchedEffect(wanted, tries) {
        if (about?.trouble != null) about = null
        if (about != null) delay(150)
        about = coroutineScope {
            val offers = async {
                try {
                    if (wanted.text.isEmpty()) emptyList() else search.offers(wanted)
                } catch (_: IOException) {
                    emptyList()
                }
            }
            try {
                About(wanted, search.narrow(wanted), offers.await())
            } catch (error: IOException) {
                About(wanted, null, trouble = error)
            }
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
    again: () -> Unit,
    change: (Wanted) -> Unit
) {
    val (inside, similar) = texts
    val list = rememberLazyListState()
    val resources = LocalResources.current
    // Something else, another list. It begins at its top again.
    var shown by rememberSaveable { mutableStateOf(wanted.address()) }
    LaunchedEffect(found?.first) {
        val address = (found?.first ?: return@LaunchedEffect).address()
        if (address != shown) list.scrollToItem(0)
        shown = address
    }
    LazyColumn(Modifier.fillMaxSize().imePadding(), list, PaddingValues(top = 12.dp, bottom = 24.dp)) {
        item("filters") {
            // If the names have trouble too, they say so already.
            val trouble = about?.trouble?.takeIf { found?.second?.trouble == null && !isGone(it) }
            FilterBar(wanted, about?.narrow, about == null, trouble?.let(resources::explain), again, change)
        }
        if (found == null) {
            if (!wanted.isAsked) savedSearches(change)
            return@LazyColumn
        }
        val hits = found.second
        val isNothing = hits.isWhole && hits.isEmpty
        item("count") { CountLine(wanted, about.takeIf { !isNothing }, similar.isNotEmpty(), change) }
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
        val isLast = inside.isEmpty() && similar.isEmpty() && hits.isWhole
        // With trouble there is a button below that tries it again.
        if (hits.hasMore && !(isLast && hits.trouble != null)) item("more") { More(hits.pages, isLast, onMore) }
        texts("inside", R.string.inside_files, inside, doing)
        texts("similar", R.string.similar, similar, doing)
        val isLooking = !hits.isWhole
        if (isLooking) {
            item("bones") { Skeleton { Column { repeat(if (hits.isEmpty) 8 else 2) { RowBones(it) } } } }
        } else if (hits.isEmpty) {
            val its = about?.takeIf { it.wanted == found.first }
            item("nothing") { NothingFound(found.first, hits, its, again, change) }
        }
        // Why nothing was found stands in the middle already.
        if (!isLooking && !(hits.isEmpty && hits.trouble != null)) {
            item("note") { Note(hits, !hits.isEmpty, again, Modifier.fillMaxWidth().padding(horizontal = 16.dp)) }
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
private fun More(pages: Int, isLast: Boolean, onMore: () -> Unit) {
    if (isLast) {
        // Whoever comes back sees what was there, before the first page came again.
        LaunchedEffect(pages) { if (pages > 0) onMore() }
        Skeleton { Column { repeat(2) { RowBones(it) } } }
    } else {
        Button(stringResource(R.string.more_files), Modifier.padding(start = 4.dp), ButtonLook.Plain, onClick = onMore)
    }
}
