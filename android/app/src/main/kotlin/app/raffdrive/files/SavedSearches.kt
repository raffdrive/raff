package app.raffdrive.files

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.Narrow
import app.raffdrive.api.models.SavedSearch
import app.raffdrive.raff
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.NameDialog
import app.raffdrive.ui.explain
import app.raffdrive.ui.rememberDoing
import java.io.IOException
import kotlinx.coroutines.launch

/** Above my files: they open like a folder, and what is in them is always up to date. */
@Composable
fun SavedSearches(inset: Dp, open: (Wanted) -> Unit) {
    val searches = LocalContext.current.raff.searches
    val all by searches.now.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { quietly { searches.load() } }
    var asked by remember { mutableStateOf<SavedSearch?>(null) }
    val some = all.orEmpty()
    // Without any height, the list would begin below them when they come.
    if (some.isEmpty()) return Spacer(Modifier.height(1.dp))
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(inset, 12.dp, inset, 4.dp),
        Arrangement.spacedBy(8.dp)
    ) {
        for (one in some) {
            Row(
                Modifier.heightIn(min = 48.dp).widthIn(max = 240.dp).clip(Look.control)
                    .background(Look.colours.panel)
                    .combinedClickable(onLongClick = { asked = one }) { open(Wanted.of(one.filters)) }
                    .padding(horizontal = 14.dp),
                Arrangement.spacedBy(8.dp),
                Alignment.CenterVertically
            ) {
                Icon(painterResource(Icons.savedSearch), null, Modifier.size(19.dp), Look.colours.accent)
                Text(
                    one.name,
                    color = Look.colours.ink,
                    style = Look.strong,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
    }
    asked?.let { AskAbout(it) { asked = null } }
}

/** In an empty search there is room for all of them. */
fun LazyListScope.savedSearches(open: (Wanted) -> Unit) = item("saved") {
    val searches = LocalContext.current.raff.searches
    val all by searches.now.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { quietly { searches.load() } }
    var asked by remember { mutableStateOf<SavedSearch?>(null) }
    val some = all.orEmpty()
    if (some.isEmpty()) return@item Nothing(stringResource(R.string.search_hint), null)
    Column {
        Section(stringResource(R.string.searches), Modifier.padding(horizontal = 16.dp))
        for (one in some) {
            SearchRow(one, { asked = one }) { open(Wanted.of(one.filters)) }
        }
    }
    asked?.let { AskAbout(it) { asked = null } }
}

@Composable
private fun SearchRow(one: SavedSearch, ask: () -> Unit, open: () -> Unit) = Row(
    Modifier.fillMaxWidth().combinedClickable(onLongClick = ask, onClick = open).heightIn(min = 56.dp)
        .padding(start = 16.dp, end = 4.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically
) {
    Icon(painterResource(Icons.savedSearch), null, Modifier.size(22.dp), Look.colours.accent)
    Text(
        one.name,
        Modifier.weight(1f),
        Look.colours.ink,
        style = Look.name,
        overflow = TextOverflow.Ellipsis,
        maxLines = 1
    )
    IconButton(Icons.more, stringResource(R.string.more, one.name), onClick = ask)
}

/** What can be done with one of them. */
@Composable
private fun AskAbout(one: SavedSearch, onClose: () -> Unit) {
    val searches = LocalContext.current.raff.searches
    var isRenaming by remember { mutableStateOf<Boolean?>(null) }
    when (isRenaming) {
        null -> {
            // The drawer closes itself, and then one of the others may come.
            var isGoingOn by remember { mutableStateOf(false) }
            Drawer(one.name, { if (!isGoingOn) onClose() }) { close ->
                DrawerItem(Icons.rename, stringResource(R.string.rename)) {
                    isGoingOn = true
                    close { isRenaming = true }
                }
                DrawerItem(Icons.bin, stringResource(R.string.remove), isDanger = true) {
                    isGoingOn = true
                    close { isRenaming = false }
                }
            }
        }

        true -> NameDialog(
            stringResource(R.string.rename_title, one.name),
            stringResource(R.string.rename),
            one.name,
            onClose
        ) { searches.rename(one, it) }

        false -> {
            val doing = rememberDoing()
            Dialog(
                stringResource(R.string.search_remove, one.name),
                onClose,
                stringResource(R.string.remove),
                { doing.start(onClose) { searches.remove(one) } },
                isBusy = doing.isBusy,
                trouble = doing.trouble
            ) { Text(stringResource(R.string.search_remove_text), color = Look.colours.mute, style = Look.body) }
        }
    }
}

/**
 * Saves the search that is open. If it is saved already, it says what can be done with it. If it was
 * a saved one before somebody changed it, they choose what becomes of the changes.
 */
@Composable
fun SaveButton(wanted: Wanted, narrow: Narrow?) {
    val searches = LocalContext.current.raff.searches
    val all by searches.now.collectAsStateWithLifecycle()
    val saved = all.orEmpty().find { Wanted.of(it.filters) == wanted }
    var asked by remember { mutableStateOf<SavedSearch?>(null) }
    var isSaving by remember { mutableStateOf(false) }
    var isAsking by remember { mutableStateOf(false) }
    var last by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(saved?.id, wanted.isAsked) { if (saved != null || !wanted.isAsked) last = saved?.id }
    val before = all.orEmpty().find { it.id == last }
    if (saved != null) {
        IconButton(Icons.more, stringResource(R.string.more, saved.name), tint = Color.White) { asked = saved }
    } else if (wanted.isAsked) {
        IconButton(Icons.saveSearch, stringResource(R.string.search_save), tint = Color.White) {
            if (before == null) isSaving = true else isAsking = true
        }
    } else {
        // Its place is kept, so the field does not get smaller while somebody types.
        Spacer(Modifier.size(48.dp))
    }
    asked?.let { AskAbout(it) { asked = null } }
    if (isAsking && before != null) {
        SaveChanges(before, wanted, { isAsking = false }) { isSaving = true }
    }
    if (isSaving) {
        val name = listOf(wanted.text, *narrow?.active.orEmpty().map { it.label }.toTypedArray())
            .filter { it.isNotEmpty() }.joinToString(", ").take(50)
        val title = stringResource(R.string.search_save)
        NameDialog(title, stringResource(R.string.save), name, { isSaving = false }, isNew = true) {
            searches.save(it, wanted)
        }
    }
}

@Composable
private fun SaveChanges(before: SavedSearch, wanted: Wanted, onClose: () -> Unit, saveNew: () -> Unit) {
    val raff = LocalContext.current.raff
    Drawer(stringResource(R.string.search_save), onClose) { close ->
        DrawerItem(Icons.savedSearch, stringResource(R.string.search_save_changes, before.name)) {
            close {}
            raff.life.launch {
                try {
                    raff.searches.keep(before, wanted)
                } catch (error: IOException) {
                    raff.notices.tell(raff.resources.explain(error))
                }
            }
        }
        DrawerItem(Icons.saveSearch, stringResource(R.string.search_save_new)) { close(saveNew) }
    }
}
