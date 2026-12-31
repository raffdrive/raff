package app.raffdrive.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.R

class SpacePart(val name: String, val bytes: Long, val colour: Color, val open: (() -> Unit)? = null)

/** What takes the space: one bar, and below it what its colours are. Stands in a column. */
@Composable
fun SpaceBar(
    parts: List<SpacePart>,
    modifier: Modifier = Modifier,
    /** What is left, if there is a limit. */
    free: Long? = null,
    whole: Long = parts.sumOf { it.bytes }
) {
    Row(
        modifier.padding(bottom = 8.dp).fillMaxWidth().height(12.dp).clip(CircleShape).background(Look.colours.track),
        Arrangement.spacedBy(2.dp)
    ) {
        val all = whole.coerceAtLeast(1).toFloat()
        for (part in parts) {
            // Also the smallest one can be seen.
            val share = (part.bytes / all).coerceAtLeast(0.006f)
            if (part.bytes > 0) Box(Modifier.weight(share).fillMaxHeight().background(part.colour))
        }
        if (free != null && free > 0) Spacer(Modifier.weight(free / all))
    }
    for (part in parts) Line(part)
    if (free != null) Line(SpacePart(stringResource(R.string.storage_free), free, Look.colours.track))
}

@Composable
private fun Line(part: SpacePart) {
    val open = part.open
    val press = if (open == null) Modifier else Modifier.clip(Look.icon).clickable(onClick = open).heightIn(min = 48.dp)
    Row(
        press.fillMaxWidth().padding(vertical = 5.dp),
        Arrangement.spacedBy(10.dp),
        Alignment.CenterVertically
    ) {
        Box(Modifier.size(12.dp).background(part.colour, RoundedCornerShape(3.dp)))
        val ink = if (open == null) Look.colours.ink else Look.colours.accent
        Text(part.name, Modifier.weight(1f), ink, style = if (open == null) Look.body else Look.strong)
        Text(LocalWords.current.size(part.bytes), color = Look.colours.mute, style = Look.body)
    }
}
