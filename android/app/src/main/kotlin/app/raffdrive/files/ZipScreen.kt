package app.raffdrive.files

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.ZipFolder
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.ui.Button
import app.raffdrive.ui.Choices
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.explain
import app.raffdrive.view.Viewing

/** A zip looks and works like a folder, but nobody can change what is in it. */
@Composable
fun ZipScreen(here: Place.Zip, open: (Place) -> Unit, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val resources = LocalResources.current
    val answer = remember(here) { raff.answers.inside(here.id, here.folder) }
    val isOffline by raff.files.isOffline.collectAsStateWithLifecycle()
    LaunchedEffect(answer, isOffline) { answer.load() }
    val zip by remember(here.id) { raff.files.item(here.id) }.collectAsStateWithLifecycle(null)
    val choices = raff.choices.now.collectAsStateWithLifecycle().value ?: Choices()
    val inside = answer.now
    val lines = remember(inside, choices.sort) { inside?.let { sorted(linesOf(it), choices.sort) } }
    val doing = remember(lines) {
        Doing({ line ->
            val item = line.item
            when {
                item.isFolder -> open(Place.Zip(here.id, item.name, item.id))

                inside!!.items.any { it.isLocked && it.id == item.id.substringAfterLast('/') } ->
                    raff.notices.tell(resources.getString(R.string.zip_locked, here.name))

                else -> {
                    val files = lines!!.map { it.item }.filter { !it.isFolder }
                    raff.viewing.value = Viewing(files, files.indexOf(item), isInside = true)
                }
            }
        })
    }
    Column(Modifier.fillMaxSize()) {
        TopBar(here.name, back, {
            zip?.let {
                IconButton(Icons.more, stringResource(R.string.more, it.name), tint = Look.colours.barInk) {
                    raff.asked.value = Asked(listOf(it))
                }
            }
        })
        FileList(
            lines?.let { Listing(it, Level.view, true) },
            choices,
            doing,
            { answer.load() },
            { Nothing(stringResource(R.string.empty_title), stringResource(R.string.zip_empty)) },
            trouble = answer.trouble?.let(resources::explain)
        ) {
            val inset = Modifier.padding(horizontal = if (choices.isTiles) 12.dp else 16.dp)
            val mine = zip
            if (mine != null && inside?.mayUnpack == true && here.folder.isEmpty()) {
                whole("unpack") {
                    Column(inset.padding(top = 12.dp)) {
                        Button(stringResource(R.string.unpack_here)) { raff.actions.unpack(mine) }
                    }
                }
            }
            if (inside?.isWhole == false) {
                whole("cut") {
                    val text = stringResource(R.string.zip_more)
                    Text(text, inset.padding(top = 12.dp), Look.colours.mute, style = Look.body)
                }
            }
        }
    }
}

/** As lines of any other folder. Nobody can change them, so there is not much to know. */
private fun linesOf(inside: ZipFolder): List<Line> = inside.items.map {
    val zip = inside.zip
    Line(
        Entry(
            // The way to it on the server, so everything that asks for a file finds this one too.
            id = if (it.isFolder) it.id else "${zip.id}/inside/files/${it.id}",
            name = it.name,
            place = "",
            isFolder = it.isFolder,
            folder = null,
            drive = "",
            level = Level.view,
            bytes = it.bytes,
            changedAt = millis(it.changedAt ?: zip.changedAt),
            changedBy = null,
            version = zip.version,
            kind = null,
            // What the scanner said about the zip counts for everything in it.
            scan = zip.scan,
            hasSmall = false,
            hasLarge = false,
            hasLink = false,
            isStarred = false,
            sharedWith = 0
        )
    )
}
