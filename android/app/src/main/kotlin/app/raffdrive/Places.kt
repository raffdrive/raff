package app.raffdrive

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation3.runtime.NavBackStack
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.runtime.NavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberDecoratedNavEntries
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import app.raffdrive.admin.AdminScreen
import app.raffdrive.admin.GroupScreen
import app.raffdrive.downloads.DownloadLine
import app.raffdrive.downloads.MaySave
import app.raffdrive.files.Asked
import app.raffdrive.files.BinScreen
import app.raffdrive.files.ChooseFolder
import app.raffdrive.files.FolderScreen
import app.raffdrive.files.HandLine
import app.raffdrive.files.KeptScreen
import app.raffdrive.files.ListScreen
import app.raffdrive.files.Lists
import app.raffdrive.files.MoreScreen
import app.raffdrive.files.Question
import app.raffdrive.files.SearchScreen
import app.raffdrive.files.Share
import app.raffdrive.files.StorageScreen
import app.raffdrive.files.TagScreen
import app.raffdrive.files.TagsScreen
import app.raffdrive.files.Wanted
import app.raffdrive.files.ZipScreen
import app.raffdrive.login.ProveDialog
import app.raffdrive.login.Who
import app.raffdrive.net.Fit
import app.raffdrive.news.NewsScreen
import app.raffdrive.photos.ChoosePlace
import app.raffdrive.photos.PhotoDrawer
import app.raffdrive.photos.PhotoScreen
import app.raffdrive.photos.SayHeldBack
import app.raffdrive.settings.DevicesScreen
import app.raffdrive.settings.SettingsScreen
import app.raffdrive.ui.BottomBar
import app.raffdrive.ui.FitLine
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.Narrower
import app.raffdrive.ui.NoticeLine
import app.raffdrive.ui.OfflineLine
import app.raffdrive.ui.SideBar
import app.raffdrive.ui.Tab
import app.raffdrive.ui.under
import app.raffdrive.uploads.UploadLine
import app.raffdrive.view.LocalOpen
import app.raffdrive.view.Viewer
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.Serializable

/** Where somebody can be. The phone may close the app at any time, and brings them back to here. */
@Serializable
sealed interface Place : NavKey {
    /** My files, the top folder of my own drive. */
    @Serializable
    data object Mine : Place

    /** The name is there before anything is known about the folder. */
    @Serializable
    data class Folder(val id: String, val name: String) : Place

    /** A zip, or a folder in it: its way ends with "/". */
    @Serializable
    data class Zip(val id: String, val name: String, val folder: String = "") : Place

    @Serializable
    data class Files(val which: Lists) : Place

    /** It begins with this. */
    @Serializable
    data class Search(val wanted: Wanted = Wanted()) : Place

    /** Of my own drive, if nothing else is said. */
    @Serializable
    data class Bin(val drive: String? = null) : Place

    @Serializable
    data object Storage : Place

    @Serializable
    data object Tags : Place

    /** The name is there before anything is known about the tag. */
    @Serializable
    data class Tag(val id: String, val name: String) : Place

    @Serializable
    data object Kept : Place

    @Serializable
    data object Photos : Place

    @Serializable
    data object News : Place

    @Serializable
    data object Settings : Place

    @Serializable
    data object Devices : Place

    /** Of the whole server, and only for admins. */
    @Serializable
    data class Admin(val showsServer: Boolean = false) : Place

    @Serializable
    data class Group(val id: String, val name: String) : Place

    /** Who may open a shared drive. */
    @Serializable
    data class DrivePeople(val folder: String, val name: String) : Place

    @Serializable
    data object More : Place
}

private val roots = listOf(Place.Mine, Place.Files(Lists.Shared), Place.Files(Lists.Recent), Place.More)

/** The way back out of every main place. Each keeps its own, so nobody loses where they were. */
class Ways(
    val stacks: List<NavBackStack<NavKey>>,
    here: Int,
    private val remember: (Int) -> Unit,
    /** Somebody goes to another place. */
    private val onMove: () -> Unit
) {
    var here by mutableStateOf(here)
        private set

    fun change(to: Int) {
        onMove()
        // A second press on the same place goes back to its beginning.
        if (to == here) stacks[to].run { while (size > 1) removeAt(lastIndex) }
        here = to
        remember(to)
    }

    fun go(place: Place) {
        // My files are where the first of them begins.
        if (place == Place.Mine) {
            if (here != 0) change(0)
            return change(0)
        }
        onMove()
        // Two quick presses open it once.
        if (stacks[here].last() != place) stacks[here].add(place)
    }

    /** The one that is open, if it is one. */
    fun folder(mine: String) = when (val place = stacks[here].last()) {
        Place.Mine -> mine
        is Place.Folder -> place.id
        else -> null
    }

    /** These are gone, so nobody stays in one of them. */
    fun leave(folders: List<String>) {
        // Of a zip, more than one folder can be open.
        fun isGone() = when (val it = stacks[here].last()) {
            is Place.Folder -> it.id in folders
            is Place.Zip -> it.id in folders
            else -> false
        }
        while (isGone()) back()
    }

    fun back() {
        onMove()
        if (stacks[here].size > 1) stacks[here].removeAt(stacks[here].lastIndex) else change(0)
    }
}

/** The frame around everything: the main places, and whatever goes on right now. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Places(who: Who.Somebody) {
    val raff = LocalContext.current.raff
    val scope = rememberCoroutineScope()
    var last by rememberSaveable { mutableStateOf(0) }
    val stacks = roots.map { rememberNavBackStack(it) }
    // A file beside the list belongs to that list, so it does not stay when somebody goes on.
    val ways = remember { Ways(stacks, last, { last = it }) { raff.viewing.value = null } }

    val open: (Place) -> Unit = { place ->
        scope.launch {
            // Reading it takes a few milliseconds. With that, the next screen begins with its files.
            if (place is Place.Folder) withTimeoutOrNull(60) { raff.files.warm(place.id) }
            ways.go(place)
        }
    }
    // The list of news is there before somebody opens it.
    val unseen by raff.files.unseen.collectAsStateWithLifecycle()
    LaunchedEffect(unseen) { raff.answers.news().load() }
    val toOpen by raff.actions.toOpen.collectAsStateWithLifecycle()
    LaunchedEffect(toOpen) {
        open(raff.actions.toOpen.getAndUpdate { null } ?: return@LaunchedEffect)
    }
    // One screen slides over the other. Nothing shines through it.
    val solid = remember {
        NavEntryDecorator<NavKey> { Box(Modifier.fillMaxSize().background(Look.colours.paper)) { it.Content() } }
    }
    val entries = stacks.map { stack ->
        rememberDecoratedNavEntries(
            stack,
            listOf(rememberSaveableStateHolderNavEntryDecorator(), solid),
            screens(who, open, ways::back)
        )
    }
    val tabs = listOf(
        Icons.files to R.string.files,
        Icons.shared to R.string.shared_short,
        Icons.recent to R.string.recent,
        Icons.places to R.string.more_places
    ).mapIndexed { index, (icon, name) -> Tab(icon, stringResource(name), ways.here == index) { ways.change(index) } }

    val isWide = Look.room.width >= 600.dp
    val isOffline by raff.files.isOffline.collectAsStateWithLifecycle()
    val fit by raff.fit.collectAsStateWithLifecycle()
    val viewing by raff.viewing.collectAsStateWithLifecycle()
    val asked by raff.asked.collectAsStateWithLifecycle()
    val shared by raff.shared.collectAsStateWithLifecycle()
    // A page of its own covers everything, for fingers and for screen readers.
    val placing by raff.placing.collectAsStateWithLifecycle()
    val hasPage = shared.isNotEmpty() || placing?.isElsewhere == true ||
        asked?.question in setOf(Question.Share, Question.Move, Question.Copy, Question.Tags)
    // The end of the line, where a new screen comes from.
    val end = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1 else 1
    val leave = EnterTransition.None togetherWith slideOutHorizontally(quick()) { it * end }
    // A phone on its side is wide too, but there both would be too low.
    val canBeBeside = Look.room.width >= 840.dp && !Look.isLow
    var isWhole by rememberSaveable { mutableStateOf(false) }
    val isBeside = canBeBeside && !isWhole
    val beside = (Look.room.width * 0.52f).coerceAtMost(Look.room.width - 440.dp)
    val taken = if (isBeside && viewing != null) beside else 0.dp
    val edge = WindowInsets.safeDrawing
    val atEnd = if (taken > 0.dp) Modifier.consumeWindowInsets(edge.only(WindowInsetsSides.End)) else Modifier
    val opened by raff.open.collectAsStateWithLifecycle()
    CompositionLocalProvider(LocalOpen provides opened.takeIf { taken > 0.dp }) {
        Narrower(taken) {
            Row(
                Modifier.fillMaxSize().background(Look.colours.paper).padding(end = taken)
                    .then(atEnd)
                    .under((viewing != null && !isBeside) || hasPage)
            ) {
                if (isWide) SideBar(tabs)
                // With the bar at the side, nothing else keeps away from the buttons of the phone.
                Column(Modifier.weight(1f).then(if (isWide) Modifier.navigationBarsPadding() else Modifier)) {
                    Box(Modifier.weight(1f)) {
                        NavDisplay(
                            // Back from any other main place leads to the files first, and then out.
                            if (ways.here == 0) entries[0] else entries[0] + entries[ways.here],
                            transitionSpec = {
                                val isTab = targetState.key.toString() in rootKeys
                                if (isTab) {
                                    none
                                } else {
                                    slideInHorizontally(quick()) { it * end } togetherWith
                                        ExitTransition.KeepUntilTransitionsFinished
                                }
                            },
                            popTransitionSpec = {
                                val isTab = initialState.key.toString() in rootKeys
                                if (isTab) none else leave
                            },
                            predictivePopTransitionSpec = { leave },
                            onBack = ways::back
                        )
                        NoticeLine(raff.notices, Modifier.align(Alignment.BottomCenter))
                    }
                    // Without a server that understands us we are offline as well, but this is the reason.
                    if (fit != Fit.Fine) {
                        FitLine(fit)
                    } else if (isOffline) {
                        OfflineLine()
                    }
                    HandLine()
                    DownloadLine()
                    UploadLine(ways.folder(who.account.folder))
                    // Whoever types needs the room.
                    if (!isWide && !WindowInsets.isImeVisible) BottomBar(tabs)
                }
            }
        }
    }
    // Over everything, so the list below stays where it is. It goes away softly, with what it showed.
    val turn = { isWhole = !isWhole }.takeIf { canBeBeside }
    Box(Modifier.fillMaxSize().under(hasPage), Alignment.CenterEnd) {
        AnimatedContent(
            viewing,
            if (isBeside) {
                Modifier.fillMaxHeight().width(
                    beside
                ).consumeWindowInsets(edge.only(WindowInsetsSides.Start))
            } else {
                Modifier
            },
            transitionSpec = { fadeIn(quick()) togetherWith fadeOut(quick()) }
        ) {
            if (it != null) Viewer(it, isBeside, turn) { raff.viewing.value = null }
        }
    }
    asked?.let { it -> Asked(it, { raff.asked.value = it }) { gone -> ways.leave(gone.map { it.id }) } }
    ProveDialog()
    MaySave()
    SayHeldBack()
    PhotoDrawer()
    placing?.let { ChoosePlace(it) }
    if (shared.isNotEmpty()) {
        ChooseFolder(
            stringResource(R.string.upload_to),
            stringResource(R.string.upload_here),
            { raff.shared.value = emptyList() }
        ) { folder, _ ->
            val uris = raff.shared.getAndUpdate { emptyList() }
            raff.life.launch { raff.uploads.add(folder, uris, isBorrowed = true) }
        }
    }
}

private val none = EnterTransition.None togetherWith ExitTransition.None
private val rootKeys = roots.map { it.toString() }.toSet()

private fun <T> quick() = tween<T>(180, easing = LinearOutSlowInEasing)

private fun screens(who: Who.Somebody, open: (Place) -> Unit, back: () -> Unit): (NavKey) -> NavEntry<NavKey> =
    entryProvider {
        entry<Place.Mine> { FolderScreen(who, who.account.folder, null, open, null) }
        entry<Place.Folder> { FolderScreen(who, it.id, it.name, open, back) }
        entry<Place.Zip> { ZipScreen(it, open, back) }
        entry<Place.Files> { ListScreen(who, it.which, open, back.takeIf { _ -> it !in roots }) }
        entry<Place.Search> { SearchScreen(it.wanted, open, back) }
        entry<Place.Bin> { BinScreen(it.drive, back) }
        entry<Place.Storage> { StorageScreen(open, back) }
        entry<Place.Tags> { TagsScreen(open, back) }
        entry<Place.Tag> { TagScreen(it.id, it.name, open, back) }
        entry<Place.Kept> { KeptScreen(open, back) }
        entry<Place.Photos> { PhotoScreen(back) }
        entry<Place.News> { NewsScreen(back) }
        entry<Place.Settings> { SettingsScreen(who, open, back) }
        entry<Place.Devices> { DevicesScreen(back) }
        entry<Place.Admin> { AdminScreen(it.showsServer, open, back) }
        entry<Place.Group> { GroupScreen(it.id, it.name, back) }
        entry<Place.DrivePeople> { Share(it.folder, it.name, isDrive = true, back) }
        entry<Place.More> { MoreScreen(who, open) }
    }
