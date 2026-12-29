package app.raffdrive.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.raffdrive.R
import app.raffdrive.net.Fit

/** The blue bar above every screen, with its title. It reaches behind the clock of the phone. */
@Composable
fun TopBar(
    title: String,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    below: (@Composable () -> Unit)? = null,
    back: Pair<Int, String> = Icons.back to stringResource(R.string.back)
) {
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    val start = if (onBack == null) 16.dp else 4.dp
    Column(Modifier.fillMaxWidth().background(Look.colours.bar).statusBarsPadding().windowInsetsPadding(sides)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = start, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (onBack != null) IconButton(back.first, back.second, tint = Color.White, onClick = onBack)
            Text(
                title,
                Modifier.weight(1f).padding(vertical = 4.dp).semantics { heading() },
                Color.White,
                style = Look.title,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )
            actions()
        }
        below?.invoke()
    }
}

/** Looks like a field and opens the search. It stands below the title of every main place. */
@Composable
fun SearchButton(onClick: () -> Unit) {
    val name = stringResource(R.string.search)
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp).heightIn(min = 48.dp)
            .background(Look.colours.paper, Look.control).clip(Look.control)
            .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 14.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically
    ) {
        Icon(painterResource(Icons.search), null, Modifier.size(20.dp), Look.colours.mute)
        Text(name, color = Look.colours.mute, style = Look.name, fontWeight = FontWeight.Normal)
    }
}

/** The bar of the search itself: the way back, and what somebody types. */
@Composable
fun SearchBar(
    text: TextFieldState,
    focus: FocusRequester,
    onBack: () -> Unit,
    /** What the search is for, if it is not for everything. */
    hint: String? = null,
    end: @Composable () -> Unit
) {
    val name = hint ?: stringResource(R.string.search)
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    val style = Look.name.copy(Look.colours.ink, fontWeight = FontWeight.Normal)
    val keyboard = LocalSoftwareKeyboardController.current
    Row(
        Modifier.fillMaxWidth().background(Look.colours.bar).statusBarsPadding().windowInsetsPadding(sides)
            .padding(4.dp, 8.dp, 4.dp, 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        IconButton(Icons.back, stringResource(R.string.back), tint = Color.White, onClick = onBack)
        Row(
            Modifier.weight(
                1f
            ).heightIn(min = 48.dp).background(Look.colours.paper, Look.control).padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(Modifier.weight(1f).padding(vertical = 10.dp)) {
                if (text.text.isEmpty()) {
                    Text(
                        name,
                        Modifier.clearAndSetSemantics {},
                        Look.colours.mute,
                        style = style,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                BasicTextField(
                    text,
                    Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = name },
                    textStyle = style,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    onKeyboardAction = { keyboard?.hide() },
                    lineLimits = TextFieldLineLimits.SingleLine,
                    cursorBrush = SolidColor(Look.colours.accent)
                )
            }
            if (text.text.isNotEmpty()) {
                IconButton(Icons.close, stringResource(R.string.search_clear)) {
                    text.clearText()
                    focus.requestFocus()
                }
            }
        }
        end()
    }
}

/** One of the few main places of the app. */
data class Tab(@DrawableRes val icon: Int, val name: String, val isHere: Boolean, val go: () -> Unit)

/** The bar below, on a phone. */
@Composable
fun BottomBar(tabs: List<Tab>) {
    Column(Modifier.background(Look.colours.paper)) {
        HorizontalDivider(color = Look.colours.line)
        Row(Modifier.fillMaxWidth().navigationBarsPadding().selectableGroup()) {
            for (tab in tabs) {
                val ink = if (tab.isHere) Look.colours.softInk else Look.colours.mute
                Column(
                    Modifier.weight(1f).heightIn(min = 56.dp).tab(tab).padding(vertical = 4.dp),
                    Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
                    Alignment.CenterHorizontally
                ) {
                    val pill = if (tab.isHere) Look.colours.selected else Color.Transparent
                    Box(Modifier.background(pill, CircleShape).padding(horizontal = 16.dp, vertical = 3.dp)) {
                        Icon(painterResource(tab.icon), null, Modifier.size(21.dp), ink)
                    }
                    TabName(tab, ink)
                }
            }
        }
    }
}

/** The slim blue bar at the side, where there is room for it. */
@Composable
fun SideBar(tabs: List<Tab>) {
    // Not the keyboard: whoever types still sees all places.
    val sides = WindowInsets.systemBars.union(WindowInsets.displayCutout)
        .only(WindowInsetsSides.Vertical + WindowInsetsSides.Start)
    Column(
        Modifier.fillMaxHeight().background(Look.colours.bar).windowInsetsPadding(sides).width(104.dp)
            .verticalScroll(rememberScrollState()).padding(8.dp).selectableGroup(),
        Arrangement.spacedBy(4.dp)
    ) {
        for (tab in tabs) {
            val ink = if (tab.isHere) Look.colours.barOnInk else Look.colours.barInk
            val back = if (tab.isHere) Look.colours.barOn else Color.Transparent
            Column(
                Modifier.fillMaxWidth().heightIn(
                    min = 64.dp
                ).clip(Look.control).background(back).tab(tab).padding(8.dp),
                Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
                Alignment.CenterHorizontally
            ) {
                Icon(painterResource(tab.icon), null, Modifier.size(22.dp), ink)
                TabName(tab, ink)
            }
        }
    }
}

private fun Modifier.tab(tab: Tab) = selectable(tab.isHere, role = Role.Tab, onClick = tab.go)

@Composable
private fun TabName(tab: Tab, ink: Color) = Text(
    tab.name,
    color = ink,
    style = Look.small,
    fontWeight = if (tab.isHere) FontWeight.SemiBold else FontWeight.Normal,
    maxLines = 1,
    overflow = TextOverflow.Ellipsis,
    // Very large letters get as small as they have to, and the name stays whole.
    autoSize = TextAutoSize.StepBased(9.sp, Look.small.fontSize)
)

/** What this phone knows stays usable. One line says that there is nothing new right now. */
@Composable
fun OfflineLine() = StateLine(Icons.offline, R.string.offline)

/** One of both needs an update. What this phone knows stays usable here too. */
@Composable
fun FitLine(fit: Fit) =
    StateLine(Icons.damaged, if (fit == Fit.AppTooOld) R.string.app_too_old else R.string.server_too_old)

@Composable
private fun StateLine(icon: Int, text: Int) {
    Row(
        Modifier.fillMaxWidth().background(
            Look.colours.panel
        )
            .padding(16.dp, 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
        Arrangement.spacedBy(10.dp),
        Alignment.CenterVertically
    ) {
        Icon(painterResource(icon), null, Modifier.size(18.dp), Look.colours.mute)
        Text(stringResource(text), color = Look.colours.mute, style = Look.body)
    }
}
