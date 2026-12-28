package app.raffdrive.files

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Level
import app.raffdrive.downloads.Stays
import app.raffdrive.raff
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.TopBar

/** What opens without a network, for the marks in lists. */
val LocalHere = compositionLocalOf { emptySet<String>() }

/** `14 files, 230 MB`, and how many are still missing. */
@Composable
fun aboutStays(it: Stays): String? {
    if (it.chosen.isEmpty()) return null
    val words = LocalWords.current
    val here = pluralStringResource(R.plurals.kept_files, it.files, it.files, words.size(it.bytes))
    if (it.missing == 0) return here
    return words.line(listOf(here, pluralStringResource(R.plurals.photos_waiting, it.missing, it.missing)), ", ")
}

/** Everything that somebody wants to have on this phone, in one list. */
@Composable
fun KeptScreen(open: (Place) -> Unit, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val stays by raff.kept.now.collectAsStateWithLifecycle()
    val now by raff.choices.now.collectAsStateWithLifecycle()
    val choices = now ?: return
    val all by remember(stays.chosen) { raff.files.following(stays.chosen) }.collectAsStateWithLifecycle(null)
    val lines = remember(all, choices.sort) { all?.let { sorted(it, choices.sort) } }
    val picked = remember { Picked() }
    val doing = doing(lines.orEmpty(), picked, open)
    val listing = lines?.let { Listing(it, Level.view, true) }
    Column(Modifier.fillMaxSize()) {
        PickBar(picked, lines.orEmpty(), null) { TopBar(stringResource(R.string.kept), back) }
        FileList(
            listing,
            choices,
            doing,
            { raff.kept.sync(isAsked = true) },
            { Nothing(stringResource(R.string.empty_kept), stringResource(R.string.empty_kept_text)) }
        ) {
            if (stays.chosen.isNotEmpty()) {
                whole("about") {
                    val inset = if (choices.isTiles) 12.dp else 16.dp
                    Section(aboutStays(stays).orEmpty(), Modifier.padding(horizontal = inset))
                }
            }
        }
    }
}
