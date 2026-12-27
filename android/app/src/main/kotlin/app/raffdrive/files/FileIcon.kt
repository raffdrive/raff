package app.raffdrive.files

import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.IntSize
import app.raffdrive.store.Entry
import app.raffdrive.ui.Look
import kotlin.math.roundToInt

private const val FOLDER =
    "M5 7.3C5 6.6 5.6 6 6.3 6h3.3c.4 0 .8.2 1 .5l.9 1.2h6.2c.7 0 1.3.6 1.3 1.3v7.7c0 .7-.6 1.3-1.3 1.3H6.3" +
        "C5.6 18 5 17.4 5 16.7z"

/**
 * White shapes on a square of 24, like single tiles of a Moroccan wall. Every part begins with a big M:
 * after a closed one, old phones do not know any more where they are.
 */
private val shapes = mapOf(
    Kind.Pdf to "M12 3l2.6 6.4L21 12l-6.4 2.6L12 21l-2.6-6.4L3 12l6.4-2.6zM12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
    Kind.Doc to "M12 3.5l8.5 8.5-8.5 8.5L3.5 12zM12 9l-3 3 3 3 3-3z",
    Kind.Text to "M5 5h14v2.6H5zM5 10.7h14v2.6H5zM5 16.4h9V19H5z",
    Kind.Sheet to "M5 5h6.2v6.2H5zM12.8 5H19v6.2h-6.2zM5 12.8h6.2V19H5zM12.8 12.8H19V19h-6.2z",
    Kind.Picture to
        "M12 4a3.6 3.6 0 0 1 3.5 4.5A3.6 3.6 0 1 1 15.5 15.5 3.6 3.6 0 1 1 8.5 15.5 3.6 3.6 0 1 1 8.5 8.5 3.6 3.6 0 0 1 12 4zM12 9.8a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4z",
    Kind.Video to "M7 4.5l12.5 7.5L7 19.5z",
    Kind.Sound to
        "M9 5l10-2v12.2a2.9 2.9 0 1 1-2-2.7V7.4l-6 1.2v8.6a2.9 2.9 0 1 1-2-2.7z",
    Kind.Zip to "M8.4 3.5h7.2l4.9 4.9v7.2l-4.9 4.9H8.4l-4.9-4.9V8.4zM9.2 9.2v5.6h5.6V9.2z",
    Kind.Other to "M6 3.5h8l4 4v13H6zM13 5v3.5h3.5z"
)

/**
 * Every tile is painted once for every size and then only copied: lists are full of them, and the
 * graphics chips of older phones get shapes with holes wrong.
 */
private val painted = LruCache<Pair<Tile, IntSize>, ImageBitmap>(60)

private data class Tile(private val shape: String, private val ink: Color, private val back: Color) : Painter() {
    override val intrinsicSize = Size.Unspecified

    override fun DrawScope.onDraw() {
        val room = IntSize(size.width.roundToInt(), size.height.roundToInt())
        if (room.width < 1 || room.height < 1) return
        val key = this@Tile to room
        drawImage(painted[key] ?: paint(room).also { painted.put(key, it) })
    }

    private fun paint(room: IntSize) = ImageBitmap(room.width, room.height).also { bitmap ->
        // In a large picture that is missing, the icon stays as small as an icon.
        val side = minOf(room.width, room.height)
        Canvas(bitmap).run {
            val paint = Paint().apply { color = back }
            drawRect(0f, 0f, room.width.toFloat(), room.height.toFloat(), paint)
            translate((room.width - side) / 2f, (room.height - side) / 2f)
            scale(side / 24f, side / 24f)
            val path = PathParser().parsePathString(shape).toPath().apply { fillType = PathFillType.EvenOdd }
            drawPath(path, paint.apply { color = ink })
        }
    }
}

/** What a file is, as a tile. */
@Composable
fun tileOf(item: Entry): Painter = tileOf(item.isFolder, item.what)

@Composable
fun tileOf(isFolder: Boolean, kind: Kind): Painter {
    val look = Look.colours
    return remember(isFolder, kind, look) {
        if (isFolder) return@remember Tile(FOLDER, look.accent, look.soft)
        val back = when (kind) {
            Kind.Pdf -> look.pdf
            Kind.Doc, Kind.Text -> look.doc
            Kind.Sheet -> look.sheet
            Kind.Picture -> look.picture
            Kind.Video, Kind.Sound -> look.video
            Kind.Zip, Kind.Other -> look.zip
        }
        Tile(shapes.getValue(kind), Color.White, back)
    }
}

@Composable
fun FileIcon(item: Entry, modifier: Modifier = Modifier) = FileIcon(item.isFolder, item.what, modifier)

@Composable
fun FileIcon(isFolder: Boolean, kind: Kind, modifier: Modifier = Modifier) =
    Image(tileOf(isFolder, kind), null, modifier.clip(Look.icon))
