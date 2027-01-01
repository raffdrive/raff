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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.raffdrive.R

/** Every value comes from DESIGN.md and stands in [Hue]. Other colours do not exist. */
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
    val number: Color,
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

private val LocalColours = staticCompositionLocalOf { Hue.Blue.light }
private val LocalHue = staticCompositionLocalOf { Hue.Blue }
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
    val strongName = text(15.5, 1.4, FontWeight.SemiBold)
    val body = text(14.5, 1.4)
    val strong = text(14.5, 1.4, FontWeight.SemiBold)
    val small = text(12.5, 1.4)
    val count = text(10.5, 1.5, FontWeight.Bold)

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
fun OnDark(content: @Composable () -> Unit) {
    val colours = LocalHue.current.dark
    CompositionLocalProvider(LocalColours provides colours) {
        MaterialTheme(schemeOf(colours, isDark = true), content = content)
    }
}

/** What is in here has less room, because something else is beside it. */
@Composable
fun Narrower(by: Dp, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalRoom provides Look.room.run { DpSize(width - by, height) }, content)

/** Google's own parts take our colours too, and never those of the wallpaper. */
private fun schemeOf(colours: Colours, isDark: Boolean) = (if (isDark) darkColorScheme() else lightColorScheme()).copy(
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

@Composable
fun Look(theme: Theme = Theme.System, hue: Hue = Hue.Blue, content: @Composable () -> Unit) {
    val isDark = if (theme == Theme.System) isSystemInDarkTheme() else theme == Theme.Dark
    val colours = if (isDark) hue.dark else hue.light
    val context = LocalContext.current
    val words = remember(LocalConfiguration.current) { Words(context) }
    val type = Typography(
        headlineSmall = Look.title, titleLarge = Look.title, titleMedium = Look.subtitle,
        bodyLarge = Look.name, bodyMedium = Look.body, bodySmall = Look.small,
        labelLarge = Look.strong, labelMedium = Look.small, labelSmall = Look.small
    )
    CompositionLocalProvider(
        LocalColours provides colours,
        LocalHue provides hue,
        LocalWords provides words,
        LocalLayoutDirection provides words.direction
    ) {
        MaterialTheme(
            colorScheme = schemeOf(colours, isDark),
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
