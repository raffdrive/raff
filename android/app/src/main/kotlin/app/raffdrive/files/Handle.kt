package app.raffdrive.files

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.raffdrive.ui.Look
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** So many screens of it make a list long. */
private const val LONG = 4
private val HIGH = 52.dp

/** A handle at the edge of a long list, as long as it moves. Whoever pulls it is anywhere at once, and reads where. */
@Composable
fun BoxScope.Handle(grid: LazyGridState, bottom: Dp, says: (item: Any) -> String?) {
    val isLong by remember(grid) {
        derivedStateOf { grid.layoutInfo.run { totalItemsCount > visibleItemsInfo.size * LONG } }
    }
    var isHeld by remember { mutableStateOf(false) }
    var isShown by remember { mutableStateOf(false) }
    LaunchedEffect(grid) {
        snapshotFlow { grid.isScrollInProgress || isHeld }.collectLatest {
            if (!it) delay(1500)
            isShown = it
        }
    }
    var room by remember { mutableIntStateOf(0) }
    val high = with(LocalDensity.current) { HIGH.toPx() }
    // Between 0 and 1. A finger knows it better than the list, which only stops at whole lines.
    var pulled by remember { mutableFloatStateOf(0f) }
    val at = {
        val last = grid.layoutInfo.run { totalItemsCount - visibleItemsInfo.size }.coerceAtLeast(1)
        if (isHeld) pulled else (grid.firstVisibleItemIndex.toFloat() / last).coerceIn(0f, 1f)
    }
    val pull = rememberDraggableState { by ->
        pulled = (pulled + by / (room - high).coerceAtLeast(1f)).coerceIn(0f, 1f)
        grid.requestScrollToItem((pulled * grid.layoutInfo.run { totalItemsCount - visibleItemsInfo.size }).toInt())
    }
    AnimatedVisibility(
        isShown && isLong,
        Modifier.align(Alignment.TopEnd).fillMaxHeight().padding(bottom = bottom).onSizeChanged { room = it.height },
        fadeIn(),
        fadeOut()
    ) {
        Row(
            // A screen reader has its own ways through a list.
            Modifier.wrapContentHeight(Alignment.Top).offset {
                IntOffset(0, (at() * (room - high)).toInt())
            }.clearAndSetSemantics {},
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically
        ) {
            if (isHeld) {
                val here by remember(grid, says) {
                    derivedStateOf { grid.layoutInfo.visibleItemsInfo.firstNotNullOfOrNull { says(it.key) } }
                }
                Text(
                    here.orEmpty(),
                    Modifier.background(Look.colours.button, Look.control).padding(14.dp, 9.dp),
                    Look.colours.buttonInk,
                    style = Look.strong,
                    maxLines = 1
                )
            }
            Box(
                Modifier.size(28.dp, HIGH).draggable(
                    pull,
                    Orientation.Vertical,
                    onDragStarted = {
                        pulled = at()
                        isHeld = true
                    },
                    onDragStopped = { isHeld = false },
                    startDragImmediately = true
                ),
                Alignment.Center
            ) {
                val ink = if (isHeld) Look.colours.accent else Look.colours.field
                Box(Modifier.size(6.dp, HIGH - 8.dp).background(ink, CircleShape))
            }
        }
    }
}
