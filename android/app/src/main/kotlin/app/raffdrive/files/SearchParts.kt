package app.raffdrive.files

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Offer
import app.raffdrive.net.Refused
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.explain
import java.io.IOException

/** One line that is always there, so what comes late moves nothing. */
@Composable
fun CountLine(wanted: Wanted, about: About?, hasSimilar: Boolean, change: (Wanted) -> Unit) {
    val words = LocalWords.current
    val narrow = about?.narrow
    val isOld = about != null && about.wanted != wanted
    // A quick answer does not flicker.
    val alpha by animateFloatAsState(if (isOld) 0.5f else 1f, tween(150, if (isOld) 150 else 0))
    Row(
        Modifier.fillMaxWidth().padding(top = 8.dp).heightIn(min = 48.dp).alpha(alpha)
            .horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically
    ) {
        if (narrow == null) return@Row
        val says = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
        if (narrow.count > 0) {
            val count = stringResource(R.string.found_count, words.count(narrow.count, narrow.isMore))
            Text(count, says, Look.colours.mute, style = Look.body, maxLines = 1)
        } else if (hasSimilar) {
            Text(stringResource(R.string.found_no_words), says, Look.colours.mute, style = Look.body, maxLines = 1)
        }
        // So much more is found without this folder.
        val all = narrow.active.find { it.filter.value == Wanted.FOLDER }?.without ?: 0
        if (wanted.text.isNotEmpty() && about.offers.isNotEmpty()) {
            val take = taking(wanted, change)
            Offers(about.offers) { if (!isOld) take(it) }
        } else if (!isOld && narrow.count > 0 && all > narrow.count) {
            val more = words.count(all - narrow.count, narrow.isMore)
            Button(stringResource(R.string.found_elsewhere, more), look = ButtonLook.Plain) {
                change(wanted.with(Wanted.FOLDER, null))
            }
        }
    }
}

/** What happens when somebody takes an offer: some of the words become filters. */
@Composable
private fun taking(wanted: Wanted, change: (Wanted) -> Unit): (Offer) -> Unit {
    val names = LocalContext.current.raff.search.names
    return { offer ->
        for (it in offer.filters) names[it.filter.value to it.value] = it.label
        change(Wanted(offer.text, wanted.filters + offer.filters.map { it.filter.value to it.value }))
    }
}

/** The file that the others should be similar to is not there. */
fun isGone(error: IOException?) = error is Refused && error.status in setOf(403, 404)

@Composable
fun NothingFound(wanted: Wanted, hits: Hits, about: About?, again: () -> Unit, change: (Wanted) -> Unit) {
    val text = wanted.text
    val trouble = hits.trouble
    if (isGone(trouble)) {
        return Nothing(stringResource(R.string.file_gone), null)
    }
    if (trouble != null) {
        return Nothing(LocalResources.current.explain(trouble), null, isTrouble = true) {
            Button(stringResource(R.string.try_again), onClick = again)
        }
    }
    val narrow = about?.narrow
    // Never a dead end: what is there without one of the filters.
    val ways = narrow?.active.orEmpty().filter { it.without > 0 && (text.isNotEmpty() || wanted.filters.size > 1) }
    val isShort = Search.isShort(text)
    // Our own quotes stand around it already.
    val shown = text.replace(Regex("^[\"“”„«]([^\"“”„«»]+)[\"“”»]$"), "$1")
    val title = when {
        Wanted.LIKE in wanted.filters && ways.isEmpty() -> stringResource(R.string.similar_none)
        text.isEmpty() || ways.isNotEmpty() -> stringResource(R.string.search_none_filters)
        isShort -> stringResource(R.string.search_none_short, shown)
        hits.insideTrouble -> stringResource(R.string.search_none_name, shown)
        else -> stringResource(R.string.search_none, shown)
    }
    val hint = stringResource(R.string.search_short_text).takeIf { isShort && text.isNotEmpty() && ways.isEmpty() }
    val take = taking(wanted, change)
    Nothing(title, hint) {
        val words = LocalWords.current
        Column(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            if (Regex("[\"“”„«][^\"“”„«»]+[\"“”»]").containsMatchIn(text)) {
                val free = text.replace(Regex("[\"“”„«»\\s]+"), " ").trim()
                Button(stringResource(R.string.search_no_quotes)) { change(wanted.copy(text = free)) }
            }
            for (offer in about?.offers.orEmpty()) {
                val name = words.line(offer.filters.map { it.label }, ", ")
                Button(stringResource(R.string.search_only, name, words.count(offer.count, offer.isMore))) {
                    take(offer)
                }
            }
            for (way in ways) {
                val count = words.count(way.without, narrow?.isMore == true)
                Button(stringResource(R.string.search_without, way.label, count)) {
                    change(wanted.with(way.filter.value, null))
                }
            }
        }
    }
}

/** Why something may be missing. */
@Composable
fun Note(hits: Hits, again: () -> Unit, modifier: Modifier) {
    val trouble = hits.trouble?.let { LocalResources.current.explain(it) }
        ?: stringResource(R.string.inside_trouble).takeIf { hits.insideTrouble }
    val count = hits.unread.toInt()
    Column(modifier) {
        if (trouble != null) {
            Trouble(trouble, Modifier.padding(top = 16.dp, bottom = 8.dp))
            Button(stringResource(R.string.try_again), onClick = again)
        } else {
            val text = when {
                count > 0 -> pluralStringResource(R.plurals.inside_unread, count, count)
                hits.hasMoreInside -> stringResource(R.string.inside_more)
                else -> return@Column
            }
            Text(text, Modifier.padding(vertical = 16.dp), Look.colours.mute, style = Look.body)
        }
    }
}
