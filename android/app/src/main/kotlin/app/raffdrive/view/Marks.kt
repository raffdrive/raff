package app.raffdrive.view

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import app.raffdrive.files.Inner

/** What a search found in a file. It opens there. */
class Marks(words: List<String>, val page: Int?) {
    val words = words.map { it.lowercase() }.distinct()
    private val any = this.words.joinToString("|") { Regex.escape(it) }.toRegex(RegexOption.IGNORE_CASE)

    fun isIn(text: String) = words.isNotEmpty() && any.containsMatchIn(text)

    /** The same with the words marked, like with a pen. */
    fun on(text: AnnotatedString, pen: Color, ink: Color): AnnotatedString {
        val found = if (words.isEmpty()) emptyList() else any.findAll(text).toList()
        if (found.isEmpty()) return text
        return AnnotatedString.Builder(text).apply {
            for (it in found) addStyle(SpanStyle(ink, background = pen), it.range.first, it.range.last + 1)
        }.toAnnotatedString()
    }

    companion object {
        /** Every second piece of the text is one of the words, as it is written there. */
        fun of(hit: Inner): Marks? {
            val words = hit.text.filterIndexed { index, _ -> index % 2 == 1 }.filter { it.isNotBlank() }
            return Marks(words, hit.page).takeIf { words.isNotEmpty() || hit.page != null }
        }
    }
}
