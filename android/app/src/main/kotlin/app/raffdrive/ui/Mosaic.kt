package app.raffdrive.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/**
 * One row of small tiles that fills from where reading starts. It shows how much of something is
 * done, for uploads and wherever other apps let a circle turn.
 */
@Composable
fun Mosaic(modifier: Modifier = Modifier, isOnDark: Boolean = false, done: () -> Float) {
    val colours = Look.colours
    val track = if (isOnDark) Color.White.copy(alpha = 0.22f) else colours.track
    val inks = if (isOnDark) Color.White to colours.gold else colours.accent to colours.second
    Canvas(modifier.height(7.dp)) {
        val gap = 3.dp.toPx()
        val count = (size.width / 23.dp.toPx()).roundToInt().coerceAtLeast(1)
        val width = (size.width - gap * (count - 1)) / count
        val filled = done().coerceIn(0f, 1f) * count
        for (tile in 0 until count) {
            val from = tile * (width + gap)
            val corner = Offset(if (layoutDirection == LayoutDirection.Rtl) size.width - from - width else from, 0f)
            val shape = Size(width, size.height)
            val round = CornerRadius(2.dp.toPx())
            drawRoundRect(track, corner, shape, round)
            // The one that is on its way comes slowly, so also a big file shows that it moves.
            val part = (filled - tile).coerceIn(0f, 1f)
            val ink = if (tile % 3 == 2) inks.second else inks.first
            if (part > 0) drawRoundRect(ink, corner, shape, round, alpha = part)
        }
    }
}
