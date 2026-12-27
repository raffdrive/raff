package app.raffdrive.ui

import android.content.Context
import android.text.format.DateFormat
import android.text.format.Formatter
import androidx.compose.runtime.staticCompositionLocalOf
import app.raffdrive.R
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Dates and sizes in the language of the phone. Made once, because making one takes longer than using it. */
class Words(private val context: Context) {
    private val locale = context.resources.configuration.locales[0]
    private val zone = ZoneId.systemDefault()
    private val clock = pattern(if (DateFormat.is24HourFormat(context)) "Hm" else "hm")
    private val dayOfYear = pattern("dMMM")
    private val medium = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale)
    private val yesterday = context.getString(R.string.yesterday)

    private fun pattern(parts: String) =
        DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, parts), locale)

    /** "2.4 MB" */
    fun size(bytes: Long): String = Formatter.formatShortFileSize(context, bytes)

    /** As short as it can be: "14:02", "Yesterday", "21 Dec", "21 Dec 2024". */
    fun short(millis: Long): String {
        val then = Instant.ofEpochMilli(millis).atZone(zone)
        val today = LocalDate.now(zone)
        return when (then.toLocalDate()) {
            today -> clock.format(then)
            today.minusDays(1) -> yesterday
            else -> (if (then.year == today.year) dayOfYear else medium).format(then)
        }
    }

    /** "21 Dec 2024, 14:02" */
    fun exactly(millis: Long): String {
        val then = Instant.ofEpochMilli(millis).atZone(zone)
        return "${medium.format(then)}, ${clock.format(then)}"
    }
}

val LocalWords = staticCompositionLocalOf<Words> { error("no words yet") }
