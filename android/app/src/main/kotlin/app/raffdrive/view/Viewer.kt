package app.raffdrive.view

import android.app.Activity
import android.content.pm.ActivityInfo
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan
import app.raffdrive.downloads.DownloadLine
import app.raffdrive.files.Asked
import app.raffdrive.files.FileIcon
import app.raffdrive.files.Kind
import app.raffdrive.files.Question
import app.raffdrive.files.isOffice
import app.raffdrive.files.isTable
import app.raffdrive.files.isZip
import app.raffdrive.files.may
import app.raffdrive.files.what
import app.raffdrive.files.wholePictureOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.NoticeLine
import app.raffdrive.ui.OnDark
import app.raffdrive.ui.asRead
import app.raffdrive.ui.asWritten
import app.raffdrive.ui.explain
import app.raffdrive.ui.under
import java.io.IOException
import kotlin.math.abs
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch

/** The files that somebody goes through, in the order in which they saw them. */
class Viewing(
    val files: List<Entry>,
    val first: Int,
    /** They are in a zip, so nobody can do much with them, and nothing changes them. */
    val isInside: Boolean = false,
    /** Where a search found something in them, by their IDs. */
    val marks: Map<String, Marks> = emptyMap()
)

/** The file that is open beside its list, on a screen with room for both. */
val LocalOpen = compositionLocalOf<String?> { null }

/** Opens a file, and all others of the same list are left and right of it. */
fun Raff.view(lines: List<Line>, line: Line, marks: Map<String, Marks> = emptyMap()) {
    val files = lines.map { it.item }.filter { (!it.isFolder && !it.isZip) || it.id == line.item.id }
    val first = files.indexOfFirst { it.id == line.item.id }.coerceAtLeast(0)
    viewing.value = Viewing(files, first, marks = marks)
}

/** What a page tells the frame around it, and the other way round. */
@Stable
class Frame {
    /** The bars above and below. A tap hides them, so nothing is in the way. */
    var hasBars by mutableStateOf(true)

    /** Only then a finger can go to the next file. */
    var canSwipe by mutableStateOf(true)

    /** Something about the page that is open, next to the size of the file. */
    var note by mutableStateOf<String?>(null)

    /** Whether the list is still beside it. Only a big screen has room for that. */
    var isBeside by mutableStateOf(false)

    /** Changes between the list beside it and the whole screen, where there is room for both. */
    var turn by mutableStateOf<(() -> Unit)?>(null)

    /** The picture that somebody changes right now. */
    var editing by mutableStateOf<Entry?>(null)
}

/** Over everything else, so the list below stays exactly as it was. On a big screen only over its side. */
@Composable
fun Viewer(viewing: Viewing, isBeside: Boolean, turn: (() -> Unit)?, onClose: () -> Unit) {
    val context = LocalContext.current
    val raff = context.raff
    val files = remember(viewing) { viewing.files.toMutableStateList() }
    val pager = rememberPagerState(viewing.first) { files.size }
    val scope = rememberCoroutineScope()
    val frame = remember { Frame() }
    SideEffect {
        frame.isBeside = isBeside
        frame.turn = turn
    }
    BackHandler { if (turn != null && !isBeside) turn() else onClose() }
    if (!isBeside) SystemBars(frame.hasBars)

    val open = openOf(pager)
    val here = files.getOrNull(open.coerceAtMost(files.lastIndex)) ?: return
    LaunchedEffect(here.id) {
        frame.note = null
        frame.canSwipe = true
        raff.handing.stop()
        raff.open.value = here.id
        if (!viewing.isInside) raff.files.wasOpened(here.id)
    }

    /** As it is now, or nothing if it is gone. */
    fun live(file: Entry) = if (viewing.isInside) flowOf(file) else raff.files.item(file.id)
    val now by remember(here.id) { live(here) }.collectAsStateWithLifecycle(here)
    LaunchedEffect(here.id) {
        // It was just deleted or moved away. Then the next one comes, like in every photo app.
        live(here).distinctUntilChanged().collect {
            if (it == null) files.removeAll { file -> file.id == here.id }
            if (files.isEmpty()) onClose()
        }
    }

    var above by remember { mutableStateOf(0) }
    var below by remember { mutableStateOf(0) }
    // On its side the film needs all of the screen. What can be done with the file is still behind the three dots.
    val hasBelow = !(Look.isLow && here.what == Kind.Video)
    val edge = WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding()
    val room = with(LocalDensity.current) {
        PaddingValues(top = above.toDp(), bottom = maxOf(below.toDp(), edge))
    }
    Box(Modifier.fillMaxSize().background(Look.colours.night)) {
        HorizontalPager(
            pager,
            Modifier.fillMaxSize().under(frame.editing != null),
            // The pictures before and after this one are there before somebody asks for them.
            beyondViewportPageCount = 1,
            pageSpacing = 16.dp,
            userScrollEnabled = frame.canSwipe && frame.editing == null,
            key = { files[it].id }
        ) { page ->
            val file = files.getOrNull(page) ?: return@HorizontalPager
            val item by remember(file.id) { live(file) }.collectAsStateWithLifecycle(file)
            Box(Modifier.fillMaxSize()) {
                val marks = viewing.marks[file.id]
                Page(item ?: file, frame, file.id == here.id, page == viewing.first, viewing.isInside, room, marks)
            }
        }
        Bar(frame.hasBars, Modifier.align(Alignment.TopCenter).under(frame.editing != null)) {
            Column(
                Modifier.onSizeChanged {
                    above = it.height
                }
            ) { Above(now ?: here, frame, viewing.isInside, onClose) }
        }
        Bar(frame.hasBars, Modifier.align(Alignment.BottomCenter).under(frame.editing != null)) {
            val sides = if (hasBelow) {
                WindowInsetsSides.Horizontal
            } else {
                WindowInsetsSides.Horizontal +
                    WindowInsetsSides.Bottom
            }
            Column(Modifier.onSizeChanged { below = it.height }) {
                if (!isBeside) Coming(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(sides)))
                if (hasBelow) Below(now ?: here, frame, viewing.isInside)
            }
        }
        frame.editing?.let { picture ->
            EditPhoto(picture) { became ->
                frame.editing = null
                if (became == null || became == picture.id) return@EditPhoto
                // It could only be saved beside the old one, so that is the next one now.
                scope.launch {
                    val new = raff.files.item(became).first() ?: return@launch
                    val place = files.indexOfFirst { it.id == picture.id } + 1
                    files.add(place, new)
                    pager.scrollToPage(place)
                }
            }
        }
        val below = if (frame.editing != null) PaddingValues(bottom = 72.dp) else room
        if (!isBeside) {
            NoticeLine(raff.notices, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(below))
        }
    }
}

/**
 * The page that nearly fills the screen. The pager has a "settled" page of its own, but that one already changes when
 * a finger lets go halfway, and then it may still slide back: the wrong name was there, and the wrong file was loading.
 */
@Composable
private fun openOf(pager: PagerState): Int {
    var open by remember(pager) { mutableIntStateOf(pager.currentPage) }
    LaunchedEffect(pager) {
        snapshotFlow { pager.currentPage.takeIf { abs(pager.currentPageOffsetFraction) < 0.1f } }
            .filterNotNull().collect { open = it }
    }
    return open
}

/** White on dark as long as this is open, and gone together with our own bars. */
@Composable
private fun SystemBars(isShown: Boolean) {
    val activity = LocalActivity.current ?: return
    val bars = remember(activity) { WindowCompat.getInsetsController(activity.window, activity.window.decorView) }
    DisposableEffect(bars) {
        val before = bars.isAppearanceLightNavigationBars
        bars.isAppearanceLightNavigationBars = false
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        onDispose {
            bars.isAppearanceLightNavigationBars = before
            bars.show(WindowInsetsCompat.Type.systemBars())
            leaveWhole(activity)
        }
    }
    LaunchedEffect(isShown) {
        if (isShown) {
            bars.show(WindowInsetsCompat.Type.systemBars())
        } else {
            bars.hide(WindowInsetsCompat.Type.systemBars())
        }
    }
}

private fun leaveWhole(activity: Activity) {
    activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
}

@Composable
private fun Bar(isShown: Boolean, modifier: Modifier, content: @Composable () -> Unit) =
    AnimatedVisibility(isShown, modifier, fadeIn(), fadeOut()) { content() }

private val Color.glass get() = copy(alpha = 0.94f)

@Composable
private fun Above(item: Entry, frame: Frame, isInside: Boolean, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top)
    val size = LocalWords.current.size(item.bytes)
    Column(Modifier.fillMaxWidth().background(Look.colours.night.glass).windowInsetsPadding(sides)) {
        Row(Modifier.heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            val out = if (frame.isBeside) Icons.close to R.string.close else Icons.back to R.string.back
            IconButton(out.first, stringResource(out.second), tint = Color.White, onClick = onClose)
            Column(Modifier.weight(1f).padding(vertical = 4.dp)) {
                Text(
                    item.name,
                    Modifier.semantics { heading() },
                    Color.White,
                    style = Look.name.asWritten(),
                    maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis
                )
                Text(
                    LocalWords.current.line(listOfNotNull(size, frame.note), ", "),
                    color = Color.White.copy(alpha = 0.75f),
                    style = Look.small,
                    maxLines = 1
                )
            }
            frame.turn?.let {
                val name = stringResource(if (frame.isBeside) R.string.film_whole else R.string.film_small)
                IconButton(if (frame.isBeside) Icons.whole else Icons.small, name, tint = Color.White, onClick = it)
            }
            if (!isInside) {
                IconButton(Icons.more, stringResource(R.string.more, item.name), tint = Color.White) {
                    raff.asked.value = Asked(listOf(item))
                }
            }
        }
        if (item.scan == Scan.not_scannable) {
            Row(
                Modifier.fillMaxWidth().padding(16.dp, 4.dp, 16.dp, 12.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterVertically
            ) {
                Icon(painterResource(Icons.notChecked), null, Modifier.size(19.dp), Color.White)
                Text(stringResource(R.string.not_checked_warning), color = Color.White, style = Look.small)
            }
        }
    }
}

@Composable
private fun Below(item: Entry, frame: Frame, isInside: Boolean) {
    val raff = LocalContext.current.raff
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
    Column(Modifier.fillMaxWidth().background(Look.colours.night.glass).windowInsetsPadding(sides)) {
        val coming by raff.handing.now.collectAsStateWithLifecycle()
        coming?.run { Mosaic(Modifier.fillMaxWidth().padding(16.dp, 10.dp, 16.dp, 0.dp), isOnDark = true) { part } }
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp)) {
            if (isInside) {
                if (item.scan == Scan.infected) return@Row
                Action(Icons.download, stringResource(R.string.download)) { raff.actions.save(listOf(item)) }
                Action(Icons.send, stringResource(R.string.send_copy)) { raff.handing.send(listOf(item)) }
                Action(Icons.openWith, stringResource(R.string.open_with)) { raff.handing.open(item) }
                return@Row
            }
            if (may(item.level, Level.manage)) {
                Action(Icons.shared, stringResource(R.string.share)) {
                    raff.asked.value = Asked(listOf(item), Question.Share)
                }
            }
            if (canEdit(item)) Action(Icons.edit, stringResource(R.string.edit)) { frame.editing = item }
            val stays by raff.kept.now.collectAsStateWithLifecycle()
            val isKept = item.id in stays.chosen
            // If it stays because of its folder, there is nothing to choose.
            if (item.scan != Scan.infected && (isKept || item.id !in stays.here)) {
                Action(
                    if (isKept) Icons.keptNot else Icons.kept,
                    stringResource(if (isKept) R.string.keep_not_short else R.string.keep_short)
                ) { raff.life.launch { raff.kept.run { if (isKept) leave(listOf(item)) else keep(listOf(item)) } } }
            }
            if (may(item.level, Level.edit)) {
                Action(Icons.bin, stringResource(R.string.remove_file)) { raff.actions.remove(listOf(item)) }
            }
        }
    }
}

/** What is on its way to this phone. The list below says it too, but nobody sees that one now. */
@Composable
private fun Coming(modifier: Modifier) {
    val now by LocalContext.current.raff.downloads.now.collectAsStateWithLifecycle()
    if (now.isShown) Column(Modifier.background(Look.colours.night).then(modifier)) { OnDark { DownloadLine() } }
}

/** What can be done with the file: an icon, and always its name too. */
@Composable
private fun RowScope.Action(
    @DrawableRes icon: Int,
    name: String,
    onClick: () -> Unit
) = Column(
    Modifier.weight(1f).clip(Look.control).clickable(role = Role.Button, onClick = onClick).heightIn(min = 60.dp)
        .padding(4.dp, 8.dp),
    Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    Alignment.CenterHorizontally
) {
    Icon(painterResource(icon), null, Modifier.size(22.dp).asRead(icon), Color.White)
    Text(name, color = Color.White, style = Look.small, textAlign = TextAlign.Center, maxLines = 3)
}

/** One file. The ones beside it are here already, but only the one that somebody sees does something. */
@Composable
private fun Page(
    item: Entry,
    frame: Frame,
    isHere: Boolean,
    isFirst: Boolean,
    isInside: Boolean,
    room: PaddingValues,
    marks: Marks?
) {
    val login = LocalContext.current.raff.login
    val kind = item.what
    when {
        item.scan == Scan.infected -> Closed(item, frame, stringResource(R.string.virus_text), false)

        // For these, the server has to look into the file itself.
        isInside && (kind == Kind.Video || kind == Kind.Sound || item.isOffice || item.isTable) ->
            Closed(item, frame, stringResource(R.string.zip_no_preview))

        kind == Kind.Video || kind == Kind.Sound -> FilmPage(item, frame, isHere, isFirst, room)

        kind == Kind.Pdf || item.isOffice -> PdfPage(item, frame, isHere, room, marks)

        item.isTable -> TablePage(item, frame, isHere, room, marks)

        // It lies on the night of the viewer in every theme.
        kind == Kind.Text -> OnDark { TextPage(item, frame, isHere, room, marks) }

        wholePictureOf(item, login) != null -> PhotoPage(item, frame, isHere)

        else -> Closed(item, frame, stringResource(R.string.no_preview))
    }
}

/** A file that cannot be shown here, and what somebody can do about it. */
@Composable
fun Closed(item: Entry, frame: Frame, why: String, canOpen: Boolean = true, tryAgain: (() -> Unit)? = null) {
    val raff = LocalContext.current.raff
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally
    ) {
        FileIcon(item, Modifier.size(80.dp))
        Text(
            why,
            Modifier.widthIn(max = 340.dp).semantics { liveRegion = LiveRegionMode.Polite },
            Color.White,
            style = Look.body,
            textAlign = TextAlign.Center
        )
        if (tryAgain != null) {
            Button(stringResource(R.string.try_again), look = ButtonLook.Main, onClick = tryAgain)
        } else if (canOpen) {
            Button(stringResource(R.string.open_with), look = ButtonLook.Main) { raff.handing.open(item) }
        }
    }
}

/** Why something did not come. "Try again" is only there if that can help. */
@Composable
fun Failed(item: Entry, frame: Frame, error: IOException, tryAgain: () -> Unit) = when (error) {
    is Locked -> Closed(item, frame, stringResource(R.string.pdf_locked_old_phone))
    is Broken -> Closed(item, frame, stringResource(R.string.preview_broken))
    else -> Closed(item, frame, LocalResources.current.explain(error), tryAgain = tryAgain)
}
