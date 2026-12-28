package app.raffdrive.view

import android.content.Context
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.exifinterface.media.ExifInterface
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Crop as CropOfServer
import app.raffdrive.api.models.Edit
import app.raffdrive.api.models.Edited
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan
import app.raffdrive.files.Kind
import app.raffdrive.files.endingOf
import app.raffdrive.files.may
import app.raffdrive.files.pictureOf
import app.raffdrive.files.what
import app.raffdrive.files.wholePictureOf
import app.raffdrive.net.Api
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.cover
import app.raffdrive.ui.explain
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val editable = setOf("", "jpg", "jpeg", "png", "webp", "avif", "bmp", "heic", "heif", "tif", "tiff")

/** The server can change it, and this person may. */
fun canEdit(item: Entry) = item.what == Kind.Picture && endingOf(item.name) in editable &&
    item.scan != Scan.infected && may(item.level, Level.edit)

/** What somebody wants to change. The same order as on the server: mirrored, turned, cut, and then smaller. */
@Stable
class Changes {
    var isMirrored by mutableStateOf(false)
        private set
    var turns by mutableIntStateOf(0)
        private set
    var crop by mutableStateOf(Crop())
    var scale by mutableFloatStateOf(1f)

    /** How big it really is, as soon as somebody knows. */
    var full by mutableStateOf<Size?>(null)
    val isSideways get() = turns % 2 == 1
    val isAny get() = isMirrored || turns > 0 || !crop.isAll || scale < 1

    /** What is left of it, in real pixels. */
    val part get() = full?.let {
        val turned = if (isSideways) Size(it.height, it.width) else it
        Size(turned.width * crop.width, turned.height * crop.height)
    }

    fun turn(quarters: Int) {
        turns = (turns + quarters) % 4
        repeat(quarters) { crop = crop.turned() }
    }

    fun mirror() {
        // What was turned to the right before is turned to the left in a mirror.
        isMirrored = !isMirrored
        turns = (4 - turns) % 4
        crop = crop.mirrored()
    }

    fun asEdit(item: Entry) = Edit(
        isMirrored,
        turns,
        item.version!!,
        crop.takeIf { !it.isAll }?.run {
            CropOfServer(
                height.toDouble(),
                left.toDouble(),
                top.toDouble(),
                width.toDouble()
            )
        },
        part?.takeIf { scale < 1 }?.let { max(1, (it.width * scale).roundToInt()) }
    )
}

/** Turns, mirrors, cuts and shrinks a picture. The server does it with the original, and keeps the old version. */
@Composable
fun EditPhoto(item: Entry, onClose: (became: String?) -> Unit) {
    val context = LocalContext.current
    val raff = context.raff
    val changes = remember(item.id) { Changes() }
    var isSaving by remember { mutableStateOf(false) }
    val close by rememberUpdatedState(onClose)
    var isOpen by remember { mutableStateOf(true) }
    val resources = LocalResources.current
    fun leave() {
        if (isSaving) raff.notices.tell(resources.getString(R.string.edit_saving))
        isOpen = false
        close(null)
    }
    BackHandler { leave() }
    LaunchedEffect(item.version) { changes.full = sizeOf(raff, item) }

    Column(Modifier.fillMaxSize().background(Look.colours.night).cover()) {
        Row(
            Modifier.fillMaxWidth().statusBarsPadding().heightIn(min = 56.dp).padding(start = 4.dp, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            IconButton(Icons.close, stringResource(R.string.cancel), tint = Color.White, onClick = ::leave)
            val title = stringResource(R.string.edit_picture)
            Text(title, Modifier.weight(1f).semantics { heading() }, Color.White, style = Look.name)
            Button(
                stringResource(R.string.save),
                look = ButtonLook.Main,
                isBusy = isSaving,
                isEnabled = changes.isAny
            ) {
                isSaving = true
                // It is saved also if somebody leaves meanwhile.
                raff.life.launch {
                    val became = save(context, raff, item, changes.asEdit(item))
                    withContext(Dispatchers.Main) {
                        isSaving = false
                        if (became != null && isOpen) close(became)
                    }
                }
            }
        }
        val dim = Modifier.alpha(if (isSaving) 0.45f else 1f)
        Stage(item, changes, !isSaving, dim.weight(1f).padding(28.dp, 16.dp))
        Row(
            dim.fillMaxWidth().navigationBarsPadding().padding(8.dp, 6.dp),
            Arrangement.Center,
            Alignment.CenterVertically
        ) {
            fun act(change: () -> Unit) = { if (!isSaving) change() }
            IconButton(
                Icons.turnLeft,
                stringResource(R.string.rotate_left),
                tint = Color.White,
                onClick = act {
                    changes.turn(3)
                }
            )
            IconButton(
                Icons.turnRight,
                stringResource(R.string.rotate_right),
                tint = Color.White,
                onClick = act {
                    changes.turn(1)
                }
            )
            IconButton(
                Icons.mirror,
                stringResource(R.string.mirror),
                tint = Color.White,
                onClick = act(changes::mirror)
            )
            Spacer(Modifier.width(12.dp))
            Sizes(changes, !isSaving)
        }
    }
}

/** On a phone, nobody wants to type how many pixels. */
@Composable
private fun Sizes(changes: Changes, isOn: Boolean) {
    val part = changes.part ?: return
    var isOpen by remember { mutableStateOf(false) }
    fun size(scale: Float) = "${(part.width * scale).roundToInt()} × ${(part.height * scale).roundToInt()}"
    val name = stringResource(R.string.edit_size)
    val says = "$name: ${size(changes.scale)}"
    Button(size(changes.scale), Modifier.semantics { contentDescription = says }, look = ButtonLook.OnDark) {
        isOpen = isOn
    }
    if (isOpen) {
        Drawer(name, { isOpen = false }) { close ->
            for (scale in listOf(1f, 0.5f, 0.25f, 0.125f)) {
                val hint = if (scale == 1f) stringResource(R.string.edit_size_all) else null
                DrawerItem(Icons.whole, size(scale), hint, isChosen = scale == changes.scale) {
                    close { changes.scale = scale }
                }
            }
        }
    }
}

@Composable
private fun Stage(item: Entry, changes: Changes, isOn: Boolean, modifier: Modifier) {
    val context = LocalContext.current
    val login = context.raff.login
    val address = remember(item.id) { wholePictureOf(item, login) }
    var seen by remember(item.id) { mutableStateOf<Size?>(null) }
    val request = remember(address) {
        ImageRequest.Builder(context).data(address).memoryCacheKey(address)
            .placeholderMemoryCacheKey(pictureOf(item, login)).build()
    }
    BoxWithConstraints(modifier.fillMaxSize(), Alignment.Center) {
        val size = seen ?: Size(4f, 3f)
        val ratio = if (changes.isSideways) size.height / size.width else size.width / size.height
        val wide = minOf(maxWidth, maxHeight * ratio)
        val high = wide / ratio
        // White, as everywhere behind pictures.
        val back = if (seen == null) Color.Transparent else Color.White
        Box(Modifier.size(wide, high).background(back), Alignment.Center) {
            AsyncImage(
                request,
                item.name,
                Modifier.requiredSize(
                    if (changes.isSideways) high else wide,
                    if (changes.isSideways) wide else high
                ).graphicsLayer {
                    rotationZ = changes.turns * 90f
                    scaleX = if (changes.isMirrored) -1f else 1f
                },
                onLoading = { now ->
                    now.painter?.intrinsicSize?.takeIf { it.isSpecified && it.width > 0 }?.let { seen = it }
                },
                onSuccess = { seen = Size(it.result.image.width.toFloat(), it.result.image.height.toFloat()) },
                contentScale = ContentScale.FillBounds
            )
            if (seen != null) Frame(changes, isOn)
        }
    }
}

/** What goes away is dark. A finger pulls the corners and the edges, or moves all of it. */
@Composable
private fun Frame(changes: Changes, isOn: Boolean) {
    val night = Look.colours.night.copy(alpha = 0.65f)
    Canvas(
        // Fingers may also begin a little outside.
        Modifier.fillMaxSize().pointerInput(isOn) { if (isOn) holdCrop(changes) }
    ) {
        val crop = changes.crop
        val left = crop.left * size.width
        val top = crop.top * size.height
        val part = Size(crop.width * size.width, crop.height * size.height)
        clipRect(left, top, left + part.width, top + part.height, ClipOp.Difference) { drawRect(night) }
        drawRect(Color.White, Offset(left, top), part, style = Stroke(2.dp.toPx()))
        val thin = Color.White.copy(alpha = 0.35f)
        for (third in 1..2) {
            val x = left + part.width * third / 3
            val y = top + part.height * third / 3
            drawLine(thin, Offset(x, top), Offset(x, top + part.height), 1.dp.toPx())
            drawLine(thin, Offset(left, y), Offset(left + part.width, y), 1.dp.toPx())
        }
        for (x in listOf(left, left + part.width)) {
            for (y in listOf(top, top + part.height)) drawCircle(Color.White, 9.dp.toPx(), Offset(x, y))
        }
    }
}

private suspend fun PointerInputScope.holdCrop(changes: Changes) = awaitEachGesture {
    val down = awaitFirstDown()
    down.consume()
    val from = changes.crop
    val handle = handleAt(
        down.position,
        Rect(
            from.left * size.width,
            from.top * size.height,
            from.right * size.width,
            from.bottom * size.height
        ),
        32.dp.toPx()
    )
    drag(down.id) {
        it.consume()
        val way = it.position - down.position
        changes.crop = from.pull(handle, way.x / size.width, way.y / size.height)
    }
}

/** The nearest one that a finger can mean. */
fun handleAt(finger: Offset, part: Rect, reach: Float): Handle {
    // Of a small part, the corners would cover all of it, and nobody could move it.
    val across = minOf(reach, part.width / 3)
    val down = minOf(reach, part.height / 3)
    val x = if (abs(finger.x - part.left) < across) {
        -1
    } else if (abs(finger.x - part.right) < across) {
        1
    } else {
        0
    }
    val y = if (abs(finger.y - part.top) < down) {
        -1
    } else if (abs(finger.y - part.bottom) < down) {
        1
    } else {
        0
    }
    return Handle.entries.first { it.across == x && it.down == y }
}

/** Only the file itself says how big it really is, and which way is up in it. */
private suspend fun sizeOf(raff: Raff, item: Entry): Size? = withContext(Dispatchers.IO) {
    try {
        val file = raff.copies.get(item)
        val told = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, told)
        if (told.outWidth <= 0) return@withContext null
        val way = ExifInterface(file.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 0)
        val size = Size(told.outWidth.toFloat(), told.outHeight.toFloat())
        if (way in 5..8) Size(size.height, size.width) else size
    } catch (_: IOException) {
        null
    }
}

/** The ID of what it became, or nothing if it did not work. Either way, somebody hears of it. */
private suspend fun save(context: Context, raff: Raff, item: Entry, edit: Edit): String? = try {
    // As long as the server takes at most: a large picture, or one that waits for others.
    val http = raff.login.api.http.newBuilder().readTimeout(5, TimeUnit.MINUTES).build()
    val id = Api(raff.login.api, http).post<Edited, _>("files/${item.id}/edit", edit).id
    raff.files.askNow()
    if (id == item.id) {
        // The new one is there before this closes, so nothing blinks.
        raff.files.item(id).first()?.let { new ->
            val address = wholePictureOf(new, raff.login)
            SingletonImageLoader.get(context)
                .execute(ImageRequest.Builder(context).data(address).memoryCacheKey(address).build())
        }
        raff.notices.tell(
            context.resources.getString(R.string.edit_saved),
            context.resources.getString(R.string.undo)
        ) {
            raff.life.launch { undo(context, raff, item) }
        }
    } else {
        raff.notices.tell(context.resources.getString(R.string.edit_saved_beside))
    }
    id
} catch (error: IOException) {
    raff.notices.tell(context.resources.explain(error))
    null
}

private suspend fun undo(context: Context, raff: Raff, item: Entry) = try {
    raff.login.api.ask<Unit>("POST", "files/${item.id}/versions/${item.version}/restore")
    raff.files.askNow()
} catch (error: IOException) {
    raff.notices.tell(context.resources.explain(error))
}
