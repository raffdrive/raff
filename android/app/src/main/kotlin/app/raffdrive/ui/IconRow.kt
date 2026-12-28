package app.raffdrive.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The height of every line in a list. With large letters it gets higher. */
val ROW = 66.dp

/** The icon of a line that is no file, as big as a file's. */
@Composable
fun LineIcon(@DrawableRes icon: Int, ink: Color = Look.colours.accent) = Box(
    Modifier.size(42.dp).background(Look.colours.soft, Look.icon),
    Alignment.Center
) { Icon(painterResource(icon), null, Modifier.size(22.dp).asRead(icon), ink) }

/** A line of a list that is no file: an icon, a name, something about it, and what can be done. */
@Composable
fun IconRow(
    icon: @Composable () -> Unit,
    name: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
    isTrouble: Boolean = false,
    inset: Dp = 16.dp,
    /** Without it the next one still belongs to this one. */
    hasEnd: Boolean = true,
    /** Something new in a list of things that somebody knows already. */
    isStrong: Boolean = false,
    /** Below the rest instead of beside it. */
    foot: @Composable () -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {}
) = Box(modifier) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = ROW).padding(start = inset, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        icon()
        Column(Modifier.weight(1f).padding(start = 14.dp, end = 8.dp)) {
            Text(name, color = Look.colours.ink, style = (if (isStrong) Look.strongName else Look.name).asWritten())
            val ink = if (isTrouble) Look.colours.danger else Look.colours.mute
            if (!hint.isNullOrEmpty()) Text(hint, color = ink, style = Look.small)
            foot()
        }
        Row(Modifier.padding(end = 4.dp), Arrangement.End, Alignment.CenterVertically, actions)
    }
    if (hasEnd) {
        HorizontalDivider(Modifier.align(Alignment.BottomEnd).padding(start = inset + 56.dp), color = Look.colours.line)
    }
}

/**
 * A line that opens something. With `isOn` it is a switch. With `turn` too, only the switch at its end
 * turns it, and a press on the rest still opens something. `does` is the word at its end that says what a press does.
 */
@Composable
fun MoreRow(
    @DrawableRes icon: Int,
    name: String,
    hint: String? = null,
    isOn: Boolean? = null,
    isTrouble: Boolean = false,
    inset: Dp = 16.dp,
    does: String? = null,
    turn: (() -> Unit)? = null,
    hasEnd: Boolean = true,
    open: () -> Unit
) {
    val press = if (isOn == null || turn != null) {
        Modifier.clickable(onClick = open)
    } else {
        Modifier.toggleable(isOn, role = Role.Switch) { open() }
    }
    val word = @Composable { room: Modifier ->
        if (does != null) Text(does, room, Look.colours.accent, style = Look.strong)
    }
    // Very large letters leave no room for a word at the end.
    val foot = @Composable { if (Look.isLarge) word(Modifier.padding(top = 6.dp)) }
    IconRow({ LineIcon(icon) }, name, press, hint, isTrouble, inset, hasEnd, foot = foot) {
        if (!Look.isLarge) word(Modifier.padding(end = 12.dp))
        if (isOn != null && turn != null) {
            val alone = Modifier.semantics { contentDescription = name }
                .toggleable(isOn, role = Role.Switch) { turn() }
            Box(alone.size(68.dp, 48.dp), Alignment.Center) { Switch(isOn) }
        } else if (isOn != null) {
            Box(Modifier.padding(end = 12.dp)) { Switch(isOn) }
        }
    }
}
