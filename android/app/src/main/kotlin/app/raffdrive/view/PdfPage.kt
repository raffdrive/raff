package app.raffdrive.view

import android.graphics.Bitmap
import android.os.ParcelFileDescriptor
import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.splineBasedDecay
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.files.isOffice
import app.raffdrive.raff
import app.raffdrive.store.Entry
import java.io.File
import java.io.IOException
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The pages of a PDF below each other. They are drawn on this phone, so it also works without a network. */
@Composable
fun PdfPage(item: Entry, frame: Frame, isHere: Boolean, room: PaddingValues, marks: Marks? = null) {
    val context = LocalContext.current
    var pdf by remember(item.version) { mutableStateOf<Pdf?>(null) }
    var first by remember(item.version) { mutableFloatStateOf(1.414f) }
    var trouble by remember(item.version) { mutableStateOf<IOException?>(null) }
    var coming by remember(item.version) { mutableStateOf<Coming?>(null) }
    var tries by remember { mutableIntStateOf(0) }
    var password by remember(item.version) { mutableStateOf<String?>(null) }
    if (isHere) {
        LaunchedEffect(item.version, tries) {
            if (pdf != null) return@LaunchedEffect
            try {
                val typed = password
                val file = when {
                    !item.isOffice -> context.raff.copies.getOrOlder(item) { coming = Coming(it, item.bytes) }.toRead()
                    typed == null -> pagesOf(context, item).toRead()
                    else -> unlockedPagesOf(context, item, typed)
                }
                // A document was opened by the server already.
                val key = typed.takeUnless { item.isOffice }
                pdf = Pdf.open(context, file, key).also { first = it.height(0) ?: first }
                trouble = null
            } catch (error: IOException) {
                trouble = error
            }
        }
    }
    DisposableEffect(pdf) {
        val mine = pdf
        onDispose { mine?.close() }
    }
    val error = trouble
    val now = pdf
    when {
        error is Locked && (item.isOffice || canUnlock) -> Unlock(error) {
            password = it
            tries += 1
        }

        error != null -> Failed(item, frame, error) {
            trouble = null
            tries += 1
        }

        now == null -> Waiting(item, coming, stringResource(R.string.pages_slow).takeIf { item.isOffice })

        else -> Pages(now, first, frame, isHere, room, marks?.page ?: 1)
    }
}

private fun File.toRead() = ParcelFileDescriptor.open(this, ParcelFileDescriptor.MODE_READ_ONLY)

private const val MOST_ZOOM = 5f

/** Wider than this, one line of text is too long to read, and too little of a page is there at once. */
private val PAGE_WIDTH = 840.dp

/** How big the pages are, and which part of them somebody sees. */
@Stable
private class Zoom(val list: LazyListState, private val scope: CoroutineScope, private val density: Density) {
    var scale by mutableFloatStateOf(1f)
        private set
    var across by mutableFloatStateOf(0f)
        private set
    var width = 0
    private var gliding: Job? = null

    fun stop() {
        gliding?.cancel()
    }

    fun move(by: Offset) {
        across = (across - by.x).coerceIn(0f, width * (scale - 1))
        list.dispatchRawDelta(-by.y)
    }

    /** What is below the fingers stays there. */
    fun change(factor: Float, around: Offset, top: Float) {
        val to = (scale * factor).coerceIn(1f, MOST_ZOOM)
        val real = to / scale
        if (real == 1f) return
        val down = list.firstVisibleItemScrollOffset + around.y - top
        scale = to
        across = ((across + around.x) * real - around.x).coerceIn(0f, width * (to - 1))
        val offset = list.firstVisibleItemScrollOffset + down * (real - 1)
        list.requestScrollToItem(list.firstVisibleItemIndex, offset.roundToInt())
    }

    fun jump(to: Float, around: Offset, top: Float) {
        stop()
        gliding = scope.launch {
            animate(scale, to) { now, _ -> change(now / scale, around, top) }
        }
    }

    fun glide(speed: Offset) {
        gliding = scope.launch {
            var last = Offset.Zero
            AnimationState(Offset.VectorConverter, Offset.Zero, speed).animateDecay(splineBasedDecay(density)) {
                move(value - last)
                last = value
            }
        }
    }
}

@Composable
private fun Pages(pdf: Pdf, first: Float, frame: Frame, isHere: Boolean, room: PaddingValues, from: Int) {
    val list = rememberLazyListState((from - 1).coerceIn(0, pdf.count - 1))
    val scope = rememberCoroutineScope()
    val resources = LocalResources.current
    // Nearly always all pages are like the first one. Whoever is not says so when it is drawn.
    val heights = remember(pdf) { mutableStateMapOf<Int, Float>() }
    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
        val density = LocalDensity.current
        val zoom = remember(list, density) { Zoom(list, scope, density) }
        zoom.width = constraints.maxWidth
        val isBig by remember { derivedStateOf { zoom.scale > 1.01f } }
        // Sharp enough for reading, and still small enough for an old phone.
        val step by remember { derivedStateOf { if (zoom.scale > 1.15f) 2 else 1 } }
        val part = (PAGE_WIDTH / maxWidth).coerceAtMost(1f)
        val pixels = (constraints.maxWidth * part * step).roundToInt().coerceAtMost(2400)
        val top = with(density) { room.calculateTopPadding().toPx() }

        LaunchedEffect(isBig, isHere) { if (isHere) frame.canSwipe = !isBig }
        val seen by remember { derivedStateOf { middleOf(list) } }
        LaunchedEffect(seen, isHere) {
            if (isHere) frame.note = resources.getString(R.string.pdf_page, seen + 1, pdf.count)
        }
        LazyColumn(
            Modifier.fillMaxSize()
                .pointerInput(zoom, top) {
                    detectTapGestures(
                        onTap = { frame.hasBars = !frame.hasBars },
                        onDoubleTap = { zoom.jump(if (zoom.scale > 1.01f) 1f else 2.5f, it, top) }
                    )
                }
                .pointerInput(zoom, top) { twoFingers(zoom, top) }
                .layout { page, room ->
                    val wide = (room.maxWidth * zoom.scale).roundToInt()
                    val all = page.measure(Constraints.fixed(wide, room.maxHeight))
                    layout(room.maxWidth, room.maxHeight) { all.place(-zoom.across.roundToInt(), 0) }
                },
            list,
            room,
            verticalArrangement = Arrangement.spacedBy(8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            userScrollEnabled = !isBig
        ) {
            items(pdf.count, { it }) { index ->
                PdfSheet(pdf, index, pixels, heights[index] ?: first, Modifier.fillMaxWidth(part)) {
                    heights[index] = it
                }
            }
        }
    }
}

private fun middleOf(list: LazyListState): Int = list.layoutInfo.run {
    val middle = (viewportStartOffset + viewportEndOffset) / 2
    visibleItemsInfo.lastOrNull { it.offset <= middle }?.index ?: 0
}

@Composable
private fun PdfSheet(pdf: Pdf, index: Int, pixels: Int, height: Float, modifier: Modifier, tell: (Float) -> Unit) {
    var drawn by remember(pdf) { mutableStateOf<Bitmap?>(pdf.drawn(index, pixels)) }
    LaunchedEffect(pdf, index, pixels) {
        if (drawn?.width == pixels) return@LaunchedEffect
        if (drawn != null) delay(150) // fingers may still be moving
        val new = pdf.draw(index, pixels) ?: return@LaunchedEffect
        drawn = new
        val real = new.height.toFloat() / new.width
        if (abs(real - height) > 0.01f) tell(real)
    }
    Box(modifier.aspectRatio(1 / height).background(Color.White)) {
        val text = stringResource(R.string.pdf_page, index + 1, pdf.count)
        drawn?.let { Image(it.asImageBitmap(), text, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds) }
    }
}

/** With two fingers, or when it is big, the fingers move the pages in every direction. */
private suspend fun PointerInputScope.twoFingers(zoom: Zoom, top: Float) = awaitEachGesture {
    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
    zoom.stop()
    val speed = VelocityTracker()
    var moved = Offset.Zero
    var middle = Offset.Zero
    var isMine = false
    do {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        val fingers = event.changes.count { it.pressed }
        if (fingers < 2 && zoom.scale <= 1.01f && !isMine) continue
        val pan = event.calculatePan()
        moved += pan
        if (fingers > 1 || moved.getDistance() > viewConfiguration.touchSlop) isMine = true
        if (!isMine) continue
        if (fingers > 1) {
            middle = event.calculateCentroid()
            zoom.change(event.calculateZoom(), middle, top)
        }
        zoom.move(pan)
        if (fingers == 1) {
            event.changes.first { it.pressed }.let(speed::addPointerInputChange)
        } else {
            speed.resetTracking()
        }
        event.changes.forEach { if (it.positionChanged()) it.consume() }
    } while (event.changes.any { it.pressed })
    if (!isMine) return@awaitEachGesture
    when {
        // Whoever makes it nearly as small as it was wants all of it back, and then the next file.
        zoom.scale in 1.001f..1.2f -> zoom.jump(1f, middle, top)

        zoom.scale > 1f -> speed.calculateVelocity().let { zoom.glide(Offset(it.x, it.y)) }
    }
}
