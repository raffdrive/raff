package app.raffdrive.files

import android.icu.text.Collator
import android.icu.text.RuleBasedCollator
import android.icu.util.ULocale

private val names = (Collator.getInstance(ULocale.ROOT) as RuleBasedCollator).apply { numericCollation = true }.freeze()

/**
 * A text that sorts like the name: "File 9" before "File 10", and "émile" next to "Emile". It is not
 * the order of the phone's language, because then every change of the language would sort all again.
 */
fun placeOf(name: String): String {
    val key = names.getCollationKey(name).toByteArray()
    return String(key, 0, key.size - 1, Charsets.ISO_8859_1) // without the 0 at its end
}
