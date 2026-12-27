package app.raffdrive.files

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.store.Line
import app.raffdrive.ui.Look
import app.raffdrive.ui.SearchBar
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.explain
import app.raffdrive.view.view
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.transformLatest

/** Finds while somebody types: first what this phone knows, then what the server knows. */
@OptIn(ExperimentalCoroutinesApi::class)
@Composable
fun SearchScreen(open: (Place) -> Unit, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val search = raff.search
    val typed = rememberTextFieldState()
    var found by remember { mutableStateOf(search.last?.takeIf { it.first == typed.text.trim().toString() }) }
    LaunchedEffect(Unit) {
        snapshotFlow { typed.text.trim().toString() }.distinctUntilChanged().transformLatest { text ->
            if (text.isEmpty()) return@transformLatest emit(null)
            if (found != null) delay(150)
            emitAll(search.find(text).flatMapLatest { hits -> raff.files.live(hits).map { text to it } })
        }.collect { now ->
            // "Nothing" is only an answer when everything is known. Until then the last one stays.
            val isAnswer = now == null || !now.second.isEmpty || now.second.run { hasNames && hasInside }
            if (now != null) search.remember(now.first, now.second)
            if (isAnswer || found?.second?.isEmpty != false) found = now
        }
    }

    // Whoever comes back from a file wants to see what was found, not the keyboard.
    val focus = remember { FocusRequester() }
    var wasHere by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!wasHere) focus.requestFocus()
        wasHere = true
    }
    val keyboard = LocalSoftwareKeyboardController.current
    val names = found?.second?.names.orEmpty()
    val inside = remember(found) {
        val ids = names.map { it.item.id }.toSet()
        found?.second?.inside.orEmpty().filter { it.first.item.id !in ids }
    }
    val all = remember(names, inside) { names + inside.map { it.first } }
    val picked = remember { Picked() }
    val doing = doing(all, picked) {
        keyboard?.hide()
        open(it)
    }
    Column(Modifier.fillMaxSize()) {
        PickBar(picked, all, null) { SearchBar(typed, focus, back) }
        val now = found
        if (now == null) {
            if (typed.text.isBlank()) Nothing(stringResource(R.string.search_hint), null)
        } else {
            Found(now.first, now.second, names, inside, doing)
        }
    }
}

@Composable
private fun Found(
    text: String,
    hits: Hits,
    names: List<Line>,
    inside: List<Pair<Line, List<String>>>,
    doing: Doing
) {
    val list = rememberLazyListState()
    // Other words, another list. It begins at its top again.
    var shown by rememberSaveable { mutableStateOf(text) }
    LaunchedEffect(text) {
        if (text != shown) list.scrollToItem(0)
        shown = text
    }
    val isLooking = !hits.hasNames || !hits.hasInside
    LazyColumn(Modifier.fillMaxSize().imePadding(), list, PaddingValues(top = 8.dp, bottom = 24.dp)) {
        items(names, { it.item.id }) { FileRow(it, null, doing, Modifier.animateItem()) }
        if (inside.isNotEmpty()) {
            item("inside") { Section(stringResource(R.string.inside_files), Modifier.padding(horizontal = 16.dp)) }
        }
        items(inside, { it.first.item.id }) { (line, around) ->
            FileRow(line, null, doing, Modifier.animateItem(), around)
        }
        if (isLooking) {
            item("bones") { Skeleton { Column { repeat(if (hits.isEmpty) 8 else 2) { RowBones(it) } } } }
        } else if (names.isEmpty() && inside.isEmpty()) {
            item("nothing") { NothingFound(text, hits) }
        }
        if (!isLooking && (hits.unread > 0 || hits.insideTrouble)) {
            item("note") { Box(Modifier.fillMaxWidth().padding(16.dp)) { Note(hits) } }
        }
    }
}

@Composable
private fun NothingFound(text: String, hits: Hits) {
    val isShort = Search.isShort(text)
    val trouble = hits.trouble
    if (trouble != null) return Nothing(LocalResources.current.explain(trouble), null, isTrouble = true)
    val title = when {
        isShort -> R.string.search_none_short
        hits.insideTrouble -> R.string.search_none_name
        else -> R.string.search_none
    }
    Nothing(stringResource(title, text), if (isShort) stringResource(R.string.search_short_text) else null)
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
