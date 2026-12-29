package app.raffdrive.view

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.ui.Colours
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import com.mikepenz.markdown.compose.Markdown
import com.mikepenz.markdown.compose.MarkdownElement
import com.mikepenz.markdown.compose.components.MarkdownComponents
import com.mikepenz.markdown.compose.components.markdownComponents
import com.mikepenz.markdown.compose.elements.MarkdownCheckBox
import com.mikepenz.markdown.compose.elements.MarkdownHighlightedCodeBlock
import com.mikepenz.markdown.compose.elements.MarkdownHighlightedCodeFence
import com.mikepenz.markdown.model.DefaultMarkdownColors
import com.mikepenz.markdown.model.DefaultMarkdownTypography
import com.mikepenz.markdown.model.State
import com.mikepenz.markdown.model.rememberMarkdownState
import dev.snipme.highlights.Highlights
import dev.snipme.highlights.model.ColorHighlight
import dev.snipme.highlights.model.SyntaxLanguage
import dev.snipme.highlights.model.SyntaxTheme
import org.intellij.markdown.ast.getTextInNode

/** Markdown as it is meant. Pictures from other servers do not come: they would learn who reads this, and when. */
@Composable
fun Marked(text: String, room: PaddingValues, marks: Marks? = null) {
    val context = LocalContext.current
    val colours = Look.colours
    val ink = colours.ink
    val body = Look.name.copy(ink, lineHeight = 26.sp, textDirection = TextDirection.Content)
    val code = TextStyle(ink, 13.sp, fontFamily = FontFamily.Monospace, lineHeight = 20.sp)
    val title = Look.title.copy(ink, textDirection = TextDirection.Content)
    val builder = remember(colours) { Highlights.Builder().theme(colours.ofCode()) }
    CompositionLocalProvider(LocalUriHandler provides remember { Leaving(context) }) {
        Markdown(
            rememberMarkdownState(text),
            colors = DefaultMarkdownColors(
                text = ink,
                codeBackground = colours.panel,
                inlineCodeBackground = colours.panel,
                dividerColor = colours.line,
                tableBackground = colours.panel,
                highlightText = ink,
                highlightBackground = colours.selected
            ),
            typography = DefaultMarkdownTypography(
                h1 = title.copy(fontSize = 25.sp), h2 = title, h3 = title.copy(fontSize = 18.sp),
                h4 = body.merge(Look.strong), h5 = body.merge(Look.strong), h6 = body.merge(Look.strong),
                text = body, code = code, inlineCode = code, quote = body.copy(colours.mute), paragraph = body,
                ordered = body, bullet = body, list = body, table = Look.body.copy(ink),
                textLink = TextLinkStyles(SpanStyle(colours.accent, textDecoration = TextDecoration.Underline))
            ),
            components = markdownComponents(
                codeBlock = { MarkdownHighlightedCodeBlock(it.content, it.node, code, builder) },
                codeFence = { MarkdownHighlightedCodeFence(it.content, it.node, code, builder) },
                checkbox = {
                    MarkdownCheckBox(it.content, it.node, body) { isDone, modifier -> Done(isDone, modifier) }
                }
            ),
            loading = { Waiting(null) },
            success = { state, components, modifier -> Parts(state, components, modifier, room, marks) },
            modifier = Modifier.fillMaxSize()
        )
    }
}

/** Part by part, so also a long one scrolls without waiting. It begins where a search found something. */
@Composable
private fun Parts(
    state: State.Success,
    components: MarkdownComponents,
    modifier: Modifier,
    room: PaddingValues,
    marks: Marks?
) {
    val parts = state.node.children
    val first = remember(state) {
        parts.indexOfFirst { marks?.isIn(it.getTextInNode(state.content).toString()) == true }.coerceAtLeast(0)
    }
    LazyColumn(modifier, rememberLazyListState(first), room) {
        items(parts) { MarkdownElement(it, components, state.content) }
    }
}

@Composable
private fun Done(isDone: Boolean, modifier: Modifier) {
    val shape = RoundedCornerShape(5.dp)
    val look = if (isDone) {
        Modifier.background(Look.colours.accent, shape)
    } else {
        Modifier.border(1.5.dp, Look.colours.field, shape)
    }
    Box(modifier.padding(top = 3.dp, end = 4.dp).size(20.dp).then(look), Alignment.Center) {
        if (isDone) Icon(painterResource(Icons.check), null, Modifier.size(15.dp), Look.colours.night)
    }
}

/** Opens a page in the browser. A document can also hold addresses that mean something else to this phone. */
private class Leaving(private val context: Context) : UriHandler {
    override fun openUri(uri: String) {
        val address = uri.toUri()
        if (address.scheme?.lowercase() !in setOf("http", "https", "mailto")) return
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, address).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            context.raff.notices.tell(context.getString(R.string.no_app))
        }
    }
}

private val languages = mapOf(
    "js" to SyntaxLanguage.JAVASCRIPT, "mjs" to SyntaxLanguage.JAVASCRIPT, "jsx" to SyntaxLanguage.JAVASCRIPT,
    "ts" to SyntaxLanguage.TYPESCRIPT, "tsx" to SyntaxLanguage.TYPESCRIPT, "py" to SyntaxLanguage.PYTHON,
    "rb" to SyntaxLanguage.RUBY, "rs" to SyntaxLanguage.RUST, "go" to SyntaxLanguage.GO,
    "java" to SyntaxLanguage.JAVA, "kt" to SyntaxLanguage.KOTLIN, "swift" to SyntaxLanguage.SWIFT,
    "c" to SyntaxLanguage.C, "h" to SyntaxLanguage.C, "cpp" to SyntaxLanguage.CPP, "hpp" to SyntaxLanguage.CPP,
    "cs" to SyntaxLanguage.CSHARP, "php" to SyntaxLanguage.PHP, "sh" to SyntaxLanguage.SHELL,
    "cjs" to SyntaxLanguage.JAVASCRIPT, "mts" to SyntaxLanguage.TYPESCRIPT, "cts" to SyntaxLanguage.TYPESCRIPT,
    "svelte" to SyntaxLanguage.TYPESCRIPT, "vue" to SyntaxLanguage.TYPESCRIPT, "kts" to SyntaxLanguage.KOTLIN,
    "bash" to SyntaxLanguage.SHELL, "dart" to SyntaxLanguage.DART, "pl" to SyntaxLanguage.PERL,
    "json" to SyntaxLanguage.JAVASCRIPT
)

/** The same few colours as on the website: what was written by hand stands out, and remarks step back. */
fun Colours.ofCode(): SyntaxTheme {
    fun of(colour: Color) = colour.toArgb() and 0xffffff
    return SyntaxTheme(
        key = "raff",
        code = of(ink), punctuation = of(ink), mark = of(ink),
        keyword = of(accent), metadata = of(accent),
        string = of(second), literal = of(number),
        comment = of(mute), multilineComment = of(mute)
    )
}

/** Longer code would take a phone too long. It is still there, only without colours. */
private const val LONGEST = 100_000

/** The lines of a program, with the colours that make it easier to read. Nothing if it has none. */
fun coloured(lines: List<String>, ending: String, ink: Colours): List<AnnotatedString>? {
    val language = languages[ending] ?: return null
    if (lines.sumOf { it.length + 1 } > LONGEST) return null
    val all = Highlights.Builder().code(lines.joinToString("\n")).theme(ink.ofCode())
        .language(language).build().getHighlights().filterIsInstance<ColorHighlight>()
    val starts = lines.runningFold(0) { at, line -> at + line.length + 1 }
    val colours = List(lines.size) { ArrayList<AnnotatedString.Range<SpanStyle>>() }
    for (it in all) {
        // A comment can go over many lines.
        var line = starts.binarySearch(it.location.start).let { at -> if (at < 0) -at - 2 else at }
        while (line < lines.size && starts[line] < it.location.end) {
            val from = maxOf(it.location.start - starts[line], 0)
            val to = minOf(it.location.end - starts[line], lines[line].length)
            if (from < to) colours[line] += AnnotatedString.Range(SpanStyle(Color(it.rgb).copy(alpha = 1f)), from, to)
            line += 1
        }
    }
    return lines.zip(colours) { line, spans -> AnnotatedString(line, spans) }
}
