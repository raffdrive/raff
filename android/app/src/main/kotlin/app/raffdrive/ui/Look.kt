@file:OptIn(ExperimentalTextApi::class)

package app.raffdrive.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.raffdrive.R

/** Every value comes from DESIGN.md. Other colours do not exist. */
@Immutable
class Colours(
    val isDark: Boolean,
    val paper: Color,
    val panel: Color,
    val ink: Color,
    val mute: Color,
    val line: Color,
    val field: Color,
    val bar: Color,
    val barInk: Color,
    val barOn: Color,
    val barOnInk: Color,
    val button: Color,
    val soft: Color,
    val softInk: Color,
    val selected: Color,
    val accent: Color,
    val second: Color,
    val track: Color,
    val danger: Color,
    val pdf: Color,
    val doc: Color,
    val sheet: Color,
    val picture: Color,
    val video: Color,
    val zip: Color
) {
    val buttonInk = Color.White
    val gold = Color(0xfff0b429)
    val goldInk = Color(0xff221802)
    val night = Color(0xff0a0d14)
    val shade = Color(0x80060e22)
}

private val light = Colours(
    isDark = false,
    paper = Color(0xffffffff), panel = Color(0xfff3f6fd), ink = Color(0xff10182e),
    mute = Color(0xff525d78), line = Color(0xffdfe5f2), field = Color(0xff8791a9),
    bar = Color(0xff1c3f94), barInk = Color(0xffdbe5ff), barOn = Color(0xffffffff), barOnInk = Color(0xff17357e),
    button = Color(0xff1c3f94), soft = Color(0xffe9eefb), softInk = Color(0xff17357e), selected = Color(0xffe0e8fa),
    accent = Color(0xff1c3f94), second = Color(0xff0f7478), track = Color(0xffd5ddef), danger = Color(0xffb3261e),
    pdf = Color(0xffb3412a), doc = Color(0xff1c4e9c), sheet = Color(0xff0f7478),
    picture = Color(0xffb06a0c), video = Color(0xff5a3b86), zip = Color(0xff4f5b73)
)
private val dark = Colours(
    isDark = true,
    paper = Color(0xff10141f), panel = Color(0xff181e2e), ink = Color(0xffe8ecf7),
    mute = Color(0xffa5afc7), line = Color(0xff2a334a), field = Color(0xff66718d),
    bar = Color(0xff172c66), barInk = Color(0xffc9d6fb), barOn = Color(0xff2f52b3), barOnInk = Color(0xffffffff),
    button = Color(0xff3a64d4), soft = Color(0xff202a44), softInk = Color(0xffb9ccff), selected = Color(0xff263a72),
    accent = Color(0xff8fb0ff), second = Color(0xff45b8b4), track = Color(0xff2c3650), danger = Color(0xffff9d92),
    pdf = Color(0xffc9563d), doc = Color(0xff3a74d0), sheet = Color(0xff1b8689),
    picture = Color(0xffb8741a), video = Color(0xff7d57b4), zip = Color(0xff65738f)
)

private val LocalColours = staticCompositionLocalOf { light }
private val LocalRoom = compositionLocalOf { DpSize.Zero }

object Look {
    val colours: Colours @Composable get() = LocalColours.current

    /** How big the app is right now. Measured here, because after turning, some phones still say the old size. */
    val room: DpSize @Composable get() = LocalRoom.current

    /** A phone on its side: every line that is not a file is one too many. */
    val isLow: Boolean @Composable get() = room.height < 480.dp

    /** Somebody needs letters that are much larger. Then names take as many lines as they need. */
    val isLarge: Boolean @Composable get() = LocalDensity.current.fontScale >= 1.4f

    private val family = FontFamily(
        listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold).map { weight ->
            Font(
                R.font.readex_pro,
                weight,
                variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight))
            )
        }
    )

    private fun text(size: Double, line: Double, weight: FontWeight = FontWeight.Normal, spacing: Double = 0.0) =
        TextStyle(
            fontFamily = family,
            fontWeight = weight,
            fontSize = size.sp,
            lineHeight = line.em,
            letterSpacing = spacing.em,
            fontFeatureSettings = "tnum"
        )

    val title = text(21.0, 1.25, FontWeight.SemiBold, -0.01)
    val subtitle = text(17.5, 1.3, FontWeight.SemiBold)
    val name = text(15.5, 1.4, FontWeight.Medium)
    val body = text(14.5, 1.4)
    val strong = text(14.5, 1.4, FontWeight.SemiBold)
    val small = text(12.5, 1.4)

    val control = RoundedCornerShape(10.dp)
    val icon = RoundedCornerShape(6.dp)
    val panel = RoundedCornerShape(16.dp)
    val drawer = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp)
    val add = RoundedCornerShape(18.dp)
}

/** What a person wrote runs the way its letters do. It still begins where everything on the screen begins. */
@Composable
fun TextStyle.asWritten(): TextStyle {
    val isRight = LocalLayoutDirection.current == LayoutDirection.Rtl
    return copy(textDirection = TextDirection.Content, textAlign = if (isRight) TextAlign.Right else TextAlign.Left)
}

/** For what is dark in every theme: pictures, films and all that lies on them. */
@Composable
fun OnDark(content: @Composable () -> Unit) = CompositionLocalProvider(LocalColours provides dark, content)

/** Google's own parts take our colours too, and never those of the wallpaper. */
@Composable
fun Look(theme: Theme = Theme.System, content: @Composable () -> Unit) {
    val isDark = if (theme == Theme.System) isSystemInDarkTheme() else theme == Theme.Dark
    val colours = if (isDark) dark else light
    val context = LocalContext.current
    val words = remember(LocalConfiguration.current) { Words(context) }
    val scheme = (if (isDark) darkColorScheme() else lightColorScheme()).copy(
        primary = colours.accent, onPrimary = if (isDark) colours.barOnInk else colours.buttonInk,
        primaryContainer = colours.soft, onPrimaryContainer = colours.softInk,
        secondaryContainer = colours.soft, onSecondaryContainer = colours.softInk,
        background = colours.paper, onBackground = colours.ink,
        surface = colours.paper, onSurface = colours.ink,
        surfaceVariant = colours.panel, onSurfaceVariant = colours.mute,
        surfaceContainerLowest = colours.paper, surfaceContainerLow = colours.paper,
        surfaceContainer = colours.paper, surfaceContainerHigh = colours.paper,
        surfaceContainerHighest = colours.track, surfaceTint = Color.Transparent,
        outline = colours.field, outlineVariant = colours.line,
        error = colours.danger, onError = colours.paper, scrim = colours.shade,
        inverseSurface = colours.ink, inverseOnSurface = colours.paper, inversePrimary = colours.track
    )
    val type = Typography(
        headlineSmall = Look.title, titleLarge = Look.title, titleMedium = Look.subtitle,
        bodyLarge = Look.name, bodyMedium = Look.body, bodySmall = Look.small,
        labelLarge = Look.strong, labelMedium = Look.small, labelSmall = Look.small
    )
    CompositionLocalProvider(
        LocalColours provides colours,
        LocalWords provides words,
        LocalLayoutDirection provides words.direction
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography = type,
            shapes = Shapes(Look.icon, Look.control, Look.panel, Look.panel, Look.panel),
            content = {
                BoxWithConstraints(Modifier.fillMaxSize()) {
                    CompositionLocalProvider(LocalRoom provides DpSize(maxWidth, maxHeight), content)
                }
            }
        )
    }
}
