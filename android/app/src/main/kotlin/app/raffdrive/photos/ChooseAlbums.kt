package app.raffdrive.photos

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import coil3.compose.AsyncImage

internal fun Album.isChosen(choice: PhotoChoice) = choice.albums?.contains(id) ?: isCamera

/** What is chosen when it closes counts. */
@Composable
internal fun ChooseAlbums(all: List<Album>, choice: PhotoChoice, onClose: (Set<String>?) -> Unit) {
    val before = remember { all.filter { it.isChosen(choice) }.map(Album::id).toSet() }
    var chosen by rememberSaveable { mutableStateOf(before.toList()) }
    Drawer(stringResource(R.string.photos_albums), { onClose(chosen.toSet().takeIf { it != before }) }) {
        AlbumLines(all, chosen) { chosen = it }
    }
}

/** Before the first one goes: which ones, and how much that is. Closing it changes nothing. */
@Composable
internal fun StartDrawer(all: List<Album>, choice: PhotoChoice, onClose: () -> Unit, start: (Set<String>?) -> Unit) {
    var chosen by rememberSaveable { mutableStateOf(all.filter { it.isChosen(choice) }.map(Album::id)) }
    val some = all.filter { it.id in chosen }
    val count = some.sumOf(Album::new)
    Drawer(stringResource(R.string.photos_which), onClose, foot = { close ->
        Column(
            Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
            Arrangement.spacedBy(4.dp)
        ) {
            val much = when {
                count > 0 -> photosAndSize(count, some.sumOf(Album::newBytes))
                some.isNotEmpty() -> stringResource(R.string.photos_all_there)
                all.isEmpty() -> stringResource(R.string.photos_none)
                else -> stringResource(R.string.photos_choose)
            }
            Text(much, color = Look.colours.ink, style = Look.strong)
            val how = if (choice.onlyWifi) R.string.photos_how_wifi else R.string.photos_how
            Text(stringResource(how), color = Look.colours.mute, style = Look.small)
            Button(
                stringResource(if (choice.folder == null) R.string.go_on else R.string.photos_start),
                Modifier.fillMaxWidth().padding(top = 8.dp),
                ButtonLook.Main,
                isEnabled = some.isNotEmpty() || all.isEmpty()
            ) {
                // Without a choice of their own, a new album of the camera counts later too.
                val isUsual = some.map(Album::id) == all.filter(Album::isCamera).map(Album::id)
                close { start(chosen.toSet().takeIf { !isUsual }) }
            }
        }
    }) {
        AlbumLines(all, chosen) { chosen = it }
    }
}

@Composable
private fun photosAndSize(count: Int, bytes: Long) =
    pluralStringResource(R.plurals.photos_count, count, count) + ", " + LocalWords.current.size(bytes)

@Composable
private fun AlbumLines(all: List<Album>, chosen: List<String>, change: (List<String>) -> Unit) {
    for (album in all) {
        val isOn = album.id in chosen
        Row(
            Modifier.fillMaxWidth().toggleable(isOn, role = Role.Checkbox) {
                change(if (it) chosen + album.id else chosen - album.id)
            }.heightIn(min = 60.dp).padding(horizontal = 20.dp, vertical = 6.dp),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterVertically
        ) {
            AsyncImage(
                album.cover,
                null,
                Modifier.size(44.dp).clip(Look.icon).background(Look.colours.line),
                contentScale = ContentScale.Crop
            )
            Column(Modifier.weight(1f)) {
                Text(
                    album.name.ifBlank {
                        stringResource(R.string.photos_no_name)
                    },
                    color = Look.colours.ink,
                    style = Look.name
                )
                Text(
                    photosAndSize(album.count, album.bytes),
                    color = Look.colours.mute,
                    style = Look.small
                )
            }
            Tick(isOn)
        }
    }
}

/** The box of a line of which several can be chosen. */
@Composable
private fun Tick(isOn: Boolean) {
    val edge = if (isOn) Look.colours.accent else Look.colours.field
    val back = if (isOn) Look.colours.accent else Color.Transparent
    Box(Modifier.size(22.dp).background(back, Look.icon).border(2.dp, edge, Look.icon), Alignment.Center) {
        if (isOn) Icon(painterResource(Icons.check), null, Modifier.size(16.dp), Look.colours.paper)
    }
}
