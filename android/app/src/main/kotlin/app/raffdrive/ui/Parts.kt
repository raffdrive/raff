package app.raffdrive.ui

import android.provider.Settings
import androidx.annotation.DrawableRes
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.add
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import kotlinx.coroutines.delay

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

enum class ButtonLook {
    Main,
    Quiet,
    Danger,
    Plain,
    PlainDanger,

    /** Around an open file, which is dark in every theme. */
    OnDark,

    /** On the line that says what happened. It has the colours of the other theme. */
    OnInk
}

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
        ButtonLook.OnDark -> Color.Transparent to Color.White
        ButtonLook.OnInk -> Color.Transparent to (if (colours.isDark) colours.bar else colours.track)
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
    @DrawableRes icon: Int,
    name: String,
    modifier: Modifier = Modifier,
    tint: Color = Look.colours.mute,
    onClick: () -> Unit
) {
    IconButton(onClick, modifier.size(48.dp)) {
        Icon(painterResource(icon), name, Modifier.size(22.dp).asRead(icon), tint)
    }
}

/** A word that opens a drawer. A screen reader first says what it is about. */
@Composable
fun WordButton(text: String, name: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val says = "$name: $text"
    Row(
        modifier.heightIn(min = 48.dp).clip(Look.control).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp).clearAndSetSemantics {
                contentDescription = says
                role = Role.Button
                onClick {
                    onClick()
                    true
                }
            },
        Arrangement.spacedBy(6.dp),
        Alignment.CenterVertically
    ) {
        Text(text, color = Look.colours.mute, style = Look.body, fontWeight = FontWeight.Medium)
        Icon(painterResource(Icons.open), null, Modifier.size(17.dp), Look.colours.mute)
    }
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
fun Bone(modifier: Modifier, shape: Shape = Look.icon) = Box(modifier.background(Look.colours.line, shape))

/** What stands there while something is on its way. A quick answer does not flicker, so it waits a moment. */
@Composable
fun Skeleton(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    var isLate by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(100)
        isLate = true
    }
    val waits = stringResource(R.string.loading)
    Box(modifier.clearAndSetSemantics { contentDescription = waits }) {
        // It has its room from the beginning, so nothing below it jumps.
        Box(if (isLate) Modifier.breathing(from = 1f) else Modifier.alpha(0f)) { content() }
    }
}

/** The yellow button for something new, at the lower edge of a screen. */
@Composable
fun YellowButton(name: String, modifier: Modifier = Modifier, onClick: () -> Unit) = Box(
    modifier.padding(16.dp).size(60.dp)
        .dropShadow(Look.add, Shadow(18.dp, Look.colours.shade.copy(alpha = 0.3f), offset = DpOffset(0.dp, 8.dp)))
        .clip(Look.add).background(Look.colours.gold).clickable(role = Role.Button, onClick = onClick),
    Alignment.Center
) { Icon(painterResource(Icons.add), name, Modifier.size(28.dp), Look.colours.goldInk) }

/** Room below a list, so its last line can get out from under the yellow button. */
@Composable
fun belowAdd() = WindowInsets.navigationBars.add(WindowInsets(bottom = 92.dp)).asPaddingValues()

/** A list keeps its place when something new comes above it. But whoever sees its top wants to see what is new. */
@Composable
fun rememberListAtTop(lines: Any): LazyListState {
    val list = rememberLazyListState()
    // Before the new lines are measured, so nobody sees the list jump.
    DisposableEffect(lines) {
        if (list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0) list.requestScrollToItem(0)
        onDispose {}
    }
    return list
}

/** An arrow points to where one gets, so it is the other way round in a language from right to left. */
@Composable
fun Modifier.asRead(@DrawableRes icon: Int): Modifier {
    val isTurned = icon in Icons.arrows && LocalLayoutDirection.current == LayoutDirection.Rtl
    return if (isTurned) scale(-1f, 1f) else this
}

/** A few choices beside each other, and always exactly one of them. With very large letters, two on a line. */
@Composable
fun <T> OneOf(options: List<Pair<T, String>>, chosen: T, modifier: Modifier = Modifier, choose: (T) -> Unit) {
    val colours = Look.colours
    val isLarge = Look.isLarge

    @Composable
    fun RowScope.Choices(some: List<Pair<T, String>>) {
        for ((one, name) in some) {
            val isIt = one == chosen
            Box(
                Modifier.weight(1f).heightIn(min = 44.dp).clip(RoundedCornerShape(7.dp))
                    .background(if (isIt) colours.button else Color.Transparent)
                    .selectable(isIt, role = Role.RadioButton) { choose(one) }.padding(8.dp),
                Alignment.Center
            ) {
                val ink = if (isIt) colours.buttonInk else colours.softInk
                Text(name, color = ink, style = if (isIt) Look.strong else Look.body, textAlign = TextAlign.Center)
            }
        }
    }
    val all = modifier.fillMaxWidth().background(colours.soft, Look.control).padding(4.dp).selectableGroup()
    if (isLarge) Column(all) { options.chunked(2).forEach { Row { Choices(it) } } } else Row(all) { Choices(options) }
}

/** An icon with a word or a number next to it. */
@Composable
fun Mark(
    @DrawableRes icon: Int,
    says: String,
    ink: Color = Look.colours.mute,
    text: String? = null,
    most: Dp = Dp.Unspecified
) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Icon(painterResource(icon), says, Modifier.size(15.dp), ink)
        if (text != null) {
            val room = Modifier.widthIn(max = most).clearAndSetSemantics {}
            Text(text, room, ink, style = Look.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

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

/** Only the picture of it. Whoever shows it says what it is for, and the whole line can be pressed. */
@Composable
fun Switch(isOn: Boolean) {
    val at by animateFloatAsState(if (isOn) 1f else 0f, label = "switch")
    val track = lerp(Look.colours.field, Look.colours.accent, at)
    Box(Modifier.size(44.dp, 26.dp).background(track, CircleShape).padding(3.dp)) {
        Box(
            Modifier.offset {
                IntOffset((18.dp.toPx() * at).toInt(), 0)
            }.size(20.dp).background(Color.White, CircleShape)
        )
    }
}

/** Lines of text and settings never run over the whole width of a tablet. */
fun Modifier.readable() = fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).widthIn(max = 720.dp)

/** What something else covers is not there for screen readers either. */
fun Modifier.under(isCovered: Boolean) = if (isCovered) clearAndSetSemantics {} else this

/** Covers what is below it also for fingers. */
fun Modifier.cover() = pointerInput(Unit) {}
