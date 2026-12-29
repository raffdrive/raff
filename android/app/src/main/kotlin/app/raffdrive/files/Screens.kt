package app.raffdrive.files

import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan
import app.raffdrive.login.Who
import app.raffdrive.net.Refused
import app.raffdrive.news.Bell
import app.raffdrive.photos.PhotoLine
import app.raffdrive.raff
import app.raffdrive.store.Line
import app.raffdrive.ui.Badge
import app.raffdrive.ui.Choices
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.SearchButton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.above
import app.raffdrive.ui.explain
import app.raffdrive.ui.readable
import app.raffdrive.view.Marks
import app.raffdrive.view.view
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flowOn

/** What this phone knows, sorted as somebody chose, and there in the first frame if it was seen before. */
@Composable
fun follow(id: String, isSorted: Boolean, flow: () -> Flow<Listing?>): Pair<Listing?, Choices> {
    val raff = LocalContext.current.raff
    val now by raff.choices.now.collectAsStateWithLifecycle()
    val choices = now ?: Choices()
    fun sort(it: Listing?, by: Choices) = if (isSorted) it?.copy(lines = sorted(it.lines, by.sort)) else it
    val first = remember(id) { sort(raff.files.shown(id), choices) }
    val listing by remember(id) {
        combine(flow(), raff.choices.now.filterNotNull(), ::sort).flowOn(Dispatchers.Default)
    }.collectAsStateWithLifecycle(first)
    return listing to choices
}

/** Asks the server behind what is shown. Nothing, or why it did not work. */
@Composable
fun ask(id: String, open: suspend () -> Unit): String? {
    val resources = LocalResources.current
    val isOffline by LocalContext.current.raff.files.isOffline.collectAsStateWithLifecycle()
    var trouble by remember(id) { mutableStateOf<String?>(null) }
    LaunchedEffect(id, isOffline) {
        trouble = try {
            open()
            null
        } catch (error: IOException) {
            val isGone = error is Refused && error.status in setOf(403, 404)
            if (isGone) resources.getString(R.string.folder_gone) else resources.explain(error)
        }
    }
    return trouble
}

suspend fun quietly(ask: suspend () -> Unit) = try {
    ask()
} catch (_: IOException) {
    // The line at the bottom says that there is no network, and the next question is soon.
}

@Composable
fun FolderScreen(who: Who.Somebody, id: String, name: String?, open: (Place) -> Unit, back: (() -> Unit)?) {
    val files = LocalContext.current.raff.files
    val (listing, choices) = follow(id, true) { files.folder(id) }
    val trouble = ask(id) { files.open(id) }
    ReportDrawnWhen { listing != null } // for measuring how long it takes until the files are there
    val picked = remember(id) { Picked() }
    val doing = doing(listing?.lines.orEmpty(), picked, open)
    val hasField = back == null && !Look.isLow
    val title = listing?.itself?.name ?: name ?: stringResource(R.string.my_files)
    val search = LocalContext.current.raff.search
    val look = {
        // From an open folder, the search begins in it.
        val here = if (back == null) Wanted() else Wanted(filters = mapOf(Wanted.FOLDER to id))
        search.names[Wanted.FOLDER to id] = title
        open(Place.Search(here))
    }
    val find = @Composable { SearchButton(look) }
    Column(Modifier.fillMaxSize()) {
        PickBar(picked, listing?.lines.orEmpty(), find.takeIf { hasField }) {
            TopBar(title, back, {
                if (!hasField) SearchIcon(look)
                val raff = LocalContext.current.raff
                val itself = listing?.itself
                if (back == null) {
                    Bell(open)
                    Me(who, open)
                } else if (itself != null) {
                    IconButton(Icons.more, stringResource(R.string.more, title), tint = Look.colours.barInk) {
                        raff.asked.value = Asked(listOf(itself))
                    }
                }
            }, find.takeIf { hasField })
        }
        Box(Modifier.weight(1f)) {
            val canAdd = may(listing?.level, Level.edit)
            val text = if (canAdd) R.string.empty_text_add else R.string.empty_text
            FileList(
                listing,
                choices,
                doing,
                { quietly { files.load(id) } },
                { Nothing(stringResource(R.string.empty_title), stringResource(text)) },
                trouble = trouble
            ) {
                if (back == null) {
                    whole("searches") {
                        SavedSearches(if (choices.isTiles) 12.dp else 16.dp) { open(Place.Search(it)) }
                    }
                }
            }
            if (canAdd &&
                !picked.isOn
            ) {
                AddButton(id, Modifier.align(Alignment.BottomEnd).above(LocalContext.current.raff.notices))
            }
        }
    }
}

/** A folder opens in its place, and a file on top of everything. */
@Composable
fun doing(
    lines: List<Line>,
    picked: Picked,
    open: (Place) -> Unit,
    /** Where a search found something in them, by their IDs. */
    marks: Map<String, Marks> = emptyMap()
): Doing {
    val raff = LocalContext.current.raff
    val now by rememberUpdatedState(lines)
    val go by rememberUpdatedState(open)
    val where by rememberUpdatedState(marks)
    return remember(picked) {
        Doing({ line ->
            if (line.item.isFolder) {
                go(Place.Folder(line.item.id, line.item.name))
            } else if (line.item.isZip && line.item.scan != Scan.infected) {
                raff.files.wasOpened(line.item.id)
                go(Place.Zip(line.item.id, line.item.name))
            } else {
                raff.view(now, line, where)
            }
        }, { raff.asked.value = Asked(listOf(it.item)) }, picked)
    }
}

/** While somebody picks files, the bar says how many, and what can be done with all of them. */
@Composable
fun PickBar(picked: Picked, lines: List<Line>, below: (@Composable () -> Unit)?, otherwise: @Composable () -> Unit) {
    if (!picked.isOn) return otherwise()
    val raff = LocalContext.current.raff
    val chosen = remember(lines, picked.ids) { lines.filter { it.item.id in picked.ids }.map { it.item } }
    if (chosen.isEmpty()) {
        // Somebody else took them away.
        LaunchedEffect(Unit) { picked.clear() }
        return otherwise()
    }
    BackHandler { picked.clear() }
    val title = pluralStringResource(R.plurals.selected, chosen.size, chosen.size)
    TopBar(title, picked::clear, {
        val ink = Look.colours.barInk
        if (chosen.size < lines.size) {
            IconButton(Icons.all, stringResource(R.string.select_all), tint = ink) {
                picked.take(lines.map { it.item.id })
            }
        }
        if (chosen.all { may(it.level, Level.edit) }) {
            IconButton(Icons.move, stringResource(R.string.move), tint = ink) {
                raff.asked.value = Asked(chosen, Question.Move, picked::clear)
            }
            IconButton(Icons.bin, stringResource(R.string.remove_file), tint = ink) {
                raff.actions.remove(chosen)
                picked.clear()
            }
        }
        IconButton(Icons.more, stringResource(R.string.more, title), tint = ink) {
            raff.asked.value = Asked(chosen, onDone = picked::clear)
        }
    }, below, Icons.close to stringResource(R.string.unselect))
}

@Composable
fun Me(who: Who.Somebody, open: (Place) -> Unit) {
    val settings = stringResource(R.string.settings)
    val press = Modifier.clip(Look.control).clickable(role = Role.Button, onClickLabel = settings) {
        open(Place.Settings())
    }
    Box(Modifier.padding(end = 12.dp).then(press).semantics { contentDescription = settings }) {
        Badge(who.account.name)
    }
}

/** The way to the search where there is no field for it. */
@Composable
private fun SearchIcon(open: () -> Unit) =
    IconButton(Icons.search, stringResource(R.string.search), tint = Look.colours.barInk, onClick = open)

/** What is shared with me, what I opened last, what has a star, and what has a public link. */
@Composable
fun ListScreen(who: Who.Somebody, which: Lists, open: (Place) -> Unit, back: (() -> Unit)?) {
    val files = LocalContext.current.raff.files
    val (listing, choices) = follow(which.id, which == Lists.Shared) { files.list(which) }
    val trouble = ask(which.id) { files.load(which) }
    val words = LocalWords.current
    val drives by files.drives.collectAsStateWithLifecycle()
    val others = if (which == Lists.Shared) drives.filter { !it.isMine } else emptyList()
    val picked = remember { Picked() }
    val doing = doing(listing?.lines.orEmpty(), picked, open)
    val (title, none, noneText) = when (which) {
        Lists.Shared -> Triple(R.string.shared, R.string.empty_shared, R.string.empty_shared_text)
        Lists.Recent -> Triple(R.string.recent, R.string.empty_recent, R.string.empty_recent_text)
        Lists.Starred -> Triple(R.string.starred, R.string.empty_starred, R.string.empty_starred_text)
        Lists.Links -> Triple(R.string.links, R.string.empty_links, R.string.empty_links_text)
    }
    Column(Modifier.fillMaxSize()) {
        val hasField = back == null && !Look.isLow
        val look = { open(Place.Search()) }
        val find = @Composable { SearchButton(look) }
        PickBar(picked, listing?.lines.orEmpty(), find.takeIf { hasField }) {
            TopBar(stringResource(title), back, {
                if (!hasField) SearchIcon(look)
                if (back == null) {
                    Bell(open)
                    Me(who, open)
                }
            }, find.takeIf { hasField })
        }
        FileList(
            listing,
            choices,
            doing,
            { quietly { files.load(which) } },
            { if (others.isEmpty()) Nothing(stringResource(none), stringResource(noneText)) },
            list = which,
            trouble = trouble
        ) {
            if (others.isNotEmpty()) {
                whole("drives") {
                    val inset = if (choices.isTiles) 12.dp else 16.dp
                    Column {
                        Section(stringResource(R.string.shared_drives), Modifier.padding(start = inset))
                        for (drive in others) {
                            val used = stringResource(R.string.used_only, words.size(drive.usedBytes))
                            MoreRow(Icons.drive, drive.name, used, inset = inset) {
                                open(Place.Folder(drive.folder, drive.name))
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun Section(name: String, modifier: Modifier = Modifier) = Text(
    name,
    modifier.padding(top = 16.dp, bottom = 6.dp).semantics { heading() },
    Look.colours.mute,
    style = Look.strong
)

/** Everything that has no place of its own in the bar. */
@Composable
fun MoreScreen(who: Who.Somebody, open: (Place) -> Unit) {
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.more_places), actions = {
            Bell(open)
            Me(who, open)
        })
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).readable()) {
            PhotoLine { open(Place.Photos) }
            val stays by LocalContext.current.raff.kept.now.collectAsStateWithLifecycle()
            MoreRow(Icons.kept, stringResource(R.string.kept), aboutStays(stays)) { open(Place.Kept) }
            MoreRow(Icons.star, stringResource(R.string.starred)) { open(Place.Files(Lists.Starred)) }
            MoreRow(Icons.tag, stringResource(R.string.tags)) { open(Place.Tags) }
            MoreRow(Icons.link, stringResource(R.string.links)) { open(Place.Files(Lists.Links)) }
            MoreRow(Icons.bin, stringResource(R.string.trash)) { open(Place.Bin()) }
            MoreRow(Icons.settings, stringResource(R.string.settings)) { open(Place.Settings()) }
            if (who.account.isAdmin) MoreRow(Icons.admin, stringResource(R.string.admin)) { open(Place.Admin()) }
        }
    }
}
