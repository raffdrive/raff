package app.raffdrive.ui

import android.content.Context
import android.content.res.Configuration
import android.icu.text.MeasureFormat
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.format.Formatter
import android.view.View
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.unit.LayoutDirection
import app.raffdrive.R
import java.text.NumberFormat
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

/**
 * Dates and sizes in the language of the words around them, and the way they are written in the country
 * of the phone. Made once, because making one takes longer than using it.
 */
class Words(phone: Context) {
    private val locale = Locale.Builder().setLanguage(phone.getString(R.string.language))
        .setRegion(phone.resources.configuration.locales[0].country.filter(Char::isLetter)).build()

    /** The screen runs like the words do, whatever other apps do on this phone. */
    val direction = if (TextUtils.getLayoutDirectionFromLocale(locale) == View.LAYOUT_DIRECTION_RTL) {
        LayoutDirection.Rtl
    } else {
        LayoutDirection.Ltr
    }
    private val context = phone.createConfigurationContext(
        Configuration(phone.resources.configuration).apply { setLocale(this@Words.locale) }
    )
    private val zone = ZoneId.systemDefault()
    private val clock = pattern(if (DateFormat.is24HourFormat(context)) "Hm" else "hm")
    private val dayOfYear = pattern("dMMM")
    private val medium = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale)
    private val measures = MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.WIDE)
    private val yesterday = context.getString(R.string.yesterday)

    private fun pattern(parts: String) =
        DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, parts), locale)

    /**
     * Several things on one line. In a language from right to left each stays whole. Otherwise an English
     * name next to a date gets mixed up with it.
     */
    fun line(parts: List<String>, between: String = " · "): String {
        if (direction == LayoutDirection.Ltr) return parts.joinToString(between)
        return parts.joinToString(between.replace(',', '،')) { "\u2068$it\u2069" }
    }

    fun line(vararg parts: String?) = line(parts.filterNotNull())

    private val numbers = NumberFormat.getIntegerInstance(locale)

    /** "1,284", or "10,000+" if nobody counted to the end. */
    fun count(number: Int, isMore: Boolean = false): String = numbers.format(number) + if (isMore) "+" else ""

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

    /** "40 seconds", "3 minutes". Not more exact than anybody can know it. */
    fun roughly(seconds: Long): String {
        val (count, unit) = when {
            seconds < 55 -> maxOf(5, (seconds + 4) / 5 * 5) to MeasureUnit.SECOND
            seconds < 90 * 60 -> maxOf(1, (seconds + 30) / 60) to MeasureUnit.MINUTE
            seconds < 48 * 3600 -> (seconds + 1800) / 3600 to MeasureUnit.HOUR
            else -> (seconds + 43_200) / 86_400 to MeasureUnit.DAY
        }
        return measures.format(Measure(count, unit))
    }

    /** "21 Dec 2024" */
    fun day(millis: Long): String = medium.format(Instant.ofEpochMilli(millis).atZone(zone))

    /** "21 Dec 2024, 14:02" */
    fun exactly(millis: Long): String {
        val then = Instant.ofEpochMilli(millis).atZone(zone)
        return line(listOf(medium.format(then), clock.format(then)), ", ")
    }
}

val LocalWords = staticCompositionLocalOf<Words> { error("no words yet") }
