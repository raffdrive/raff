package app.raffdrive.view

import androidx.compose.animation.core.SnapSpec
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import app.raffdrive.files.pictureHere
import app.raffdrive.files.pictureOf
import app.raffdrive.files.wholePictureOf
import app.raffdrive.net.Refused
import app.raffdrive.raff
import app.raffdrive.store.Entry
import coil3.network.HttpException
import coil3.request.ImageRequest
import java.io.IOException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import me.saket.telephoto.ExperimentalTelephotoApi
import me.saket.telephoto.zoomable.Viewport
import me.saket.telephoto.zoomable.ZoomSpec
import me.saket.telephoto.zoomable.coil3.ZoomableAsyncImage
import me.saket.telephoto.zoomable.rememberZoomableImageState
import me.saket.telephoto.zoomable.rememberZoomableState
import me.saket.telephoto.zoomable.spatial.CoordinateSpace

/** A picture that two fingers or a double tap make bigger. The small one of the list is there at once. */
@OptIn(ExperimentalTelephotoApi::class)
@Composable
fun PhotoPage(item: Entry, frame: Frame, isHere: Boolean) {
    val context = LocalContext.current
    val login = context.raff.login
    val zoom = rememberZoomableState(ZoomSpec(maxZoomFactor = 6f))
    val state = rememberZoomableImageState(zoom)
    var trouble by remember(item.version) { mutableStateOf<Throwable?>(null) }
    var tries by remember { mutableIntStateOf(0) }
    val request = remember(item.version, item.hasLarge, tries) {
        val address = pictureHere(item, context.raff.copies)?.path ?: wholePictureOf(item, login)
        ImageRequest.Builder(context).data(address).memoryCacheKey(address)
            .placeholderMemoryCacheKey(pictureOf(item, login))
            .listener(onError = { _, result -> trouble = result.throwable }).build()
    }
    if (isHere) {
        // Whoever makes it nearly as small as it was wants all of it back, and then the next file.
        LaunchedEffect(zoom) {
            snapshotFlow { zoom.zoomFraction ?: 0f }.collectLatest {
                delay(200)
                if (it > 0 && it < 0.04f) zoom.resetZoom()
            }
        }
        LaunchedEffect(zoom) { snapshotFlow { (zoom.zoomFraction ?: 0f) < 0.02f }.collect { frame.canSwipe = it } }
    } else {
        LaunchedEffect(Unit) { zoom.resetZoom(SnapSpec()) }
    }
    val error = trouble
    if (error != null) {
        // A picture that came and cannot be drawn is broken. Everything else may work the next time.
        val why = if (error is HttpException) Refused(error.response.code, null) else error as? IOException
        Failed(item, frame, why ?: Broken()) {
            trouble = null
            tries += 1
        }
        return
    }
    if (!state.isImageDisplayed && !state.isPlaceholderDisplayed) Waiting(null)
    // Many drawings are black on nothing. A little smaller than the picture, so no photo gets a white edge.
    Canvas(Modifier.fillMaxSize()) {
        if (!state.isImageDisplayed && !state.isPlaceholderDisplayed) return@Canvas
        val bounds = with(zoom.coordinateSystem) { contentBounds.rectIn(CoordinateSpace.Viewport) }.deflate(1f)
        if (bounds.width > 0 && bounds.height > 0) drawRect(Color.White, bounds.topLeft, bounds.size)
    }
    ZoomableAsyncImage(
        request,
        item.name,
        Modifier.fillMaxSize(),
        state = state,
        onClick = { frame.hasBars = !frame.hasBars }
    )
}
