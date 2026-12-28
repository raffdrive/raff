package app.raffdrive.going

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mosaic

/** Something that is on its way stands in one line at the bottom, wherever somebody is. */
@Composable
fun GoingLine(
    title: String,
    more: String,
    part: Float,
    isOver: Boolean,
    /** What did not work, and what a press on it does. */
    trouble: Pair<String, () -> Unit>?,
    /** Shows all files that are on their way. */
    show: (() -> Unit)? = null,
    buttons: @Composable RowScope.() -> Unit
) {
    val press = if (show == null) Modifier else Modifier.clip(Look.control).clickable(onClick = show)
    HorizontalDivider(color = Look.colours.line)
    Column(
        Modifier.fillMaxWidth().background(Look.colours.paper)
            .padding(bottom = 12.dp)
    ) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(
                Modifier.weight(1f).then(press).padding(vertical = 6.dp).clearAndSetSemantics {
                    if (show != null) {
                        role = Role.Button
                        onClick {
                            show()
                            true
                        }
                    }
                    contentDescription = title
                    stateDescription = more
                    if (!isOver) progressBarRangeInfo = ProgressBarRangeInfo(part, 0f..1f)
                }
            ) {
                Text(
                    title,
                    color = Look.colours.ink,
                    style = Look.strong,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
                if (more.isNotEmpty()) {
                    Text(
                        more,
                        color = Look.colours.mute,
                        style = Look.small,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            buttons()
        }
        if (trouble != null) {
            val (text, show) = trouble
            Button(text, Modifier.padding(start = 4.dp), ButtonLook.PlainDanger, onClick = show)
        }
        Mosaic(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) { part }
    }
}
