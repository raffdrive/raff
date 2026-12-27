package app.raffdrive.ui

import android.provider.Settings
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp

/** Something that works or waits right now, like a pressed button. Nothing ever turns in a circle. */
fun Modifier.breathing(isOn: Boolean = true, from: Float = 0.75f): Modifier = if (!isOn) {
    this
} else {
    composed {
        val context = LocalContext.current
        val moves = remember {
            Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0
        }
        if (!moves) return@composed graphicsLayer { alpha = from }
        val breath by rememberInfiniteTransition().animateFloat(
            from,
            0.45f,
            infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse)
        )
        graphicsLayer { alpha = breath }
    }
}

enum class ButtonLook { Main, Quiet, Danger, Plain, PlainDanger }

/** While it works it keeps its words and its width, and breathes. */
@Composable
fun Button(
    text: String,
    modifier: Modifier = Modifier,
    look: ButtonLook = ButtonLook.Quiet,
    isBusy: Boolean = false,
    isEnabled: Boolean = true,
    onClick: () -> Unit
) {
    val colours = Look.colours
    val (back, ink) = when (look) {
        ButtonLook.Main -> colours.button to colours.buttonInk
        ButtonLook.Quiet -> colours.soft to colours.softInk
        ButtonLook.Danger -> colours.soft to colours.danger
        ButtonLook.Plain -> Color.Transparent to colours.accent
        ButtonLook.PlainDanger -> Color.Transparent to colours.danger
    }
    val isPlain = back == Color.Transparent
    TextButton(
        onClick = { if (!isBusy) onClick() },
        modifier = modifier.heightIn(min = 48.dp).breathing(isBusy),
        enabled = isEnabled,
        shape = Look.control,
        colors = ButtonDefaults.textButtonColors(
            back,
            ink,
            back.copy(alpha = back.alpha * 0.45f),
            ink.copy(alpha = 0.45f)
        ),
        contentPadding = PaddingValues(horizontal = if (isPlain) 12.dp else 17.dp, vertical = 12.dp),
        content = { Text(text, style = Look.strong) }
    )
}

/** A button that is only an icon. Its name is what a screen reader says. */
@Composable
fun IconButton(
    icon: ImageVector,
    name: String,
    modifier: Modifier = Modifier,
    tint: Color = Look.colours.mute,
    onClick: () -> Unit
) {
    IconButton(onClick, modifier.size(48.dp)) { Icon(icon, name, Modifier.size(22.dp), tint) }
}

/** What went wrong, and what helps. Screen readers say it right away. */
@Composable
fun Trouble(text: String?, modifier: Modifier = Modifier) {
    if (text != null) {
        Text(text, modifier.semantics { liveRegion = LiveRegionMode.Assertive }, Look.colours.danger, style = Look.body)
    }
}

/** The grey shape of something that is still on its way. */
@Composable
fun Bone(modifier: Modifier) = Box(modifier.background(Look.colours.line, Look.icon))

/** The first and the last name, like on a door. */
@Composable
fun Badge(name: String, modifier: Modifier = Modifier) {
    val words = name.trim().split(Regex("\\s+"))
    val letters = listOfNotNull(words.first(), words.last().takeIf { words.size > 1 })
        .joinToString("") { word -> word.codePoints().limit(1).toArray().let { String(it, 0, it.size) } }
    Box(
        modifier.size(38.dp).background(Look.colours.gold, Look.control).clearAndSetSemantics {},
        Alignment.Center
    ) {
        // It stays inside its square, also with very large letters.
        Text(letters.uppercase(), color = Look.colours.goldInk, style = Look.strong, maxLines = 1)
    }
}
