package app.raffdrive.files

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.serialization.Serializable
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl

/** What a search asks for: words, and filters by the names that they have in the address of the website. */
@Serializable
data class Wanted(val text: String = "", val filters: Map<String, String> = emptyMap()) {
    /** With only a folder there is nothing to look for yet. */
    val isAsked get() = text.isNotEmpty() || filters.keys.any { it != FOLDER }

    /** Everything that the server has to know. Its days are the days of this phone. */
    fun question(vararg more: Pair<String, String?>): Array<Pair<String, String?>> {
        val words = "text" to text.ifEmpty { null }
        return arrayOf(words, *filters.toList().toTypedArray(), "zone" to ZoneId.systemDefault().id, *more)
    }

    fun with(filter: String, value: String?) =
        copy(filters = if (value == null) filters - filter else filters + (filter to value))

    /** As the website has it behind the `?`. */
    fun address(): String {
        val url = HttpUrl.Builder().scheme("http").host("raff")
        if (text.isNotEmpty()) url.addQueryParameter("text", text)
        for ((filter, value) in filters) url.addQueryParameter(filter, value)
        return url.build().encodedQuery.orEmpty()
    }

    companion object {
        /** The filter for everything in one folder. */
        const val FOLDER = "in"

        /** The one for what is about the same as a file. */
        const val LIKE = "like"
        private val known = app.raffdrive.api.models.Filter.entries.map { it.value }

        fun of(address: String): Wanted {
            val url = "http://raff/?$address".toHttpUrl()
            val filters = known.mapNotNull { name -> url.queryParameter(name)?.let { name to it } }
            return Wanted(url.queryParameter("text").orEmpty(), filters.toMap())
        }

        /** From three days before until three days after, for what belongs together. */
        fun around(millis: Long): Wanted {
            val day = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()).toLocalDate()
            return Wanted(filters = mapOf("date" to days(day.minusDays(3), day.plusDays(3))))
        }

        fun days(from: LocalDate, until: LocalDate) = if (from == until) "$from" else "$from..$until"
    }
}
