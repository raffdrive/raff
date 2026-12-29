@file:OptIn(ExperimentalMaterial3Api::class)

package app.raffdrive.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import kotlinx.coroutines.launch

/**
 * Everything that is only for looking or choosing comes from below: a handle, a title, and then the
 * list. `close` lets it slide away first and then does what was chosen.
 */
@Composable
fun Drawer(
    title: String?,
    onClose: () -> Unit,
    /** A picture before the title. */
    beside: (@Composable () -> Unit)? = null,
    /** All of it, however long. */
    isWhole: Boolean = false,
    /** Stays below the list, however long that is. */
    foot: (@Composable ColumnScope.(close: (then: () -> Unit) -> Unit) -> Unit)? = null,
    content: @Composable ColumnScope.(close: (then: () -> Unit) -> Unit) -> Unit
) {
    val sheet =
        rememberBottomSheetState(SheetValue.Hidden, enabledValues = setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    ModalBottomSheet(
        onClose,
        sheetState = sheet,
        shape = Look.drawer,
        containerColor = Look.colours.paper,
        contentColor = Look.colours.ink,
        tonalElevation = 0.dp,
        scrimColor = Look.colours.shade,
        // The clock of the phone stays white, on the dark that covers the screen.
        properties = ModalBottomSheetProperties(
            isAppearanceLightStatusBars = false,
            isAppearanceLightNavigationBars = !Look.colours.isDark
        ),
        dragHandle = {
            Box(
                Modifier.padding(
                    top = 10.dp,
                    bottom = 6.dp
                ).size(36.dp, 4.dp).background(Look.colours.field, CircleShape)
            )
        }
    ) {
        var isClosing by remember { mutableStateOf(false) }
        val close: (then: () -> Unit) -> Unit = close@{ then ->
            // A second tap while it slides away is not a second wish.
            if (isClosing) return@close
            isClosing = true
            scope.launch { sheet.hide() }.invokeOnCompletion {
                onClose()
                then()
            }
        }
        Column(
            Modifier.weight(1f, fill = false).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(bottom = 12.dp)
        ) {
            if (title != null) {
                Row(
                    Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
                    Arrangement.spacedBy(14.dp),
                    Alignment.CenterVertically
                ) {
                    beside?.invoke()
                    Text(
                        title,
                        Modifier.weight(1f).semantics { heading() },
                        Look.colours.ink,
                        style = Look.subtitle.asWritten(),
                        maxLines = if (isWhole || Look.isLarge) Int.MAX_VALUE else 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            content(close)
        }
        foot?.invoke(this, close)
    }
}

/** A line of a drawer. */
@Composable
fun DrawerItem(
    @DrawableRes icon: Int,
    text: String,
    hint: String? = null,
    isDanger: Boolean = false,
    isChosen: Boolean? = null,
    onClick: () -> Unit
) = DrawerItem(
    {
        Icon(
            painterResource(icon),
            null,
            Modifier.size(22.dp).asRead(icon),
            Look.colours.run {
                if (isDanger) danger else mute
            }
        )
    },
    text,
    hint,
    isDanger,
    isChosen,
    onClick = onClick
)

/** With something else than an icon before it, such as a colour. */
@Composable
fun DrawerItem(
    mark: @Composable () -> Unit,
    text: String,
    hint: String? = null,
    isDanger: Boolean = false,
    isChosen: Boolean? = null,
    /** At the end of the line, such as how many there are. */
    end: String? = null,
    onClick: () -> Unit
) {
    Row(
        Modifier.fillMaxWidth().clickable(
            onClick = onClick
        ).heightIn(min = 48.dp).padding(horizontal = 20.dp, vertical = 4.dp),
        Arrangement.spacedBy(18.dp),
        Alignment.CenterVertically
    ) {
        mark()
        Column(Modifier.weight(1f)) {
            Text(text, color = if (isDanger) Look.colours.danger else Look.colours.ink, style = Look.name)
            if (hint != null) Text(hint, color = Look.colours.mute, style = Look.small)
        }
        if (end != null) Text(end, color = Look.colours.mute, style = Look.body)
        if (isChosen == true) {
            Icon(
                painterResource(Icons.check),
                stringResource(R.string.chosen),
                Modifier.size(20.dp),
                Look.colours.accent
            )
        }
    }
}
