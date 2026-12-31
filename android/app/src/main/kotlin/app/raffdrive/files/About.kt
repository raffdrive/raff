package app.raffdrive.files

import android.content.res.Resources
import android.icu.text.ListFormatter
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Access
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan
import app.raffdrive.login.LocalAccount
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.OneOf
import app.raffdrive.ui.ROW
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import java.text.NumberFormat
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.Locale
import kotlin.math.roundToInt

/** What was in this file before. Any of it can come back, as the newest one. */
@Composable
fun Versions(item: Entry, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    val doing = rememberDoing()
    val answer = remember(item.id) { raff.answers.versions(item.id) }
    LaunchedEffect(answer, item.version) { answer.load() }
    var restoring by remember { mutableStateOf<String?>(null) }
    Drawer(stringResource(R.string.versions_of, item.name), onClose) {
        val versions = answer.now
        if (versions == null) {
            if (answer.trouble != null) Again(answer) else Skeleton { Column { repeat(2) { RowBones(it) } } }
            return@Drawer
        }
        Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
        for (one in versions) {
            val date = words.exactly(Instant.parse(one.createdAt).toEpochMilli())
            val name = if (one.isNewest) stringResource(R.string.version_now) else date
            val about = listOfNotNull(date.takeIf { one.isNewest }, one.createdBy, words.size(one.bytes))
            IconRow({ LineIcon(Icons.versions) }, name, hint = words.line(about)) {
                IconButton(Icons.download, stringResource(R.string.download)) { raff.actions.saveVersion(item, one) }
                if (!one.isNewest && may(item.level, Level.edit)) {
                    Button(
                        stringResource(R.string.restore),
                        look = ButtonLook.Plain,
                        isBusy = restoring == one.id
                    ) {
                        if (restoring != null) return@Button
                        restoring = one.id
                        doing.start {
                            try {
                                raff.login.api.ask<Unit>("POST", "files/${item.id}/versions/${one.id}/restore")
                                quietly { raff.files.askNow() }
                                answer.load()
                            } finally {
                                restoring = null
                            }
                        }
                    }
                }
            }
        }
    }
}

private enum class Side { Details, Activity }

/** Everything that Raff knows about a file, and what happened to it. */
@Composable
fun Details(item: Entry, onClose: () -> Unit, ask: (Question) -> Unit) {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    val resources = LocalResources.current
    val mayShare = may(item.level, Level.manage)
    val versions = remember(item.id) { raff.answers.versions(item.id) }
    val access = remember(item.id) { raff.answers.access(item.id) }
    LaunchedEffect(item.version) { if (!item.isFolder) versions.load() }
    LaunchedEffect(access) { if (mayShare) access.load() }
    val mine = LocalAccount.current.folder
    val home by produceState<Pair<String, Place>?>(null, item.folder) { value = raff.homeOf(item, mine, resources) }
    var side by rememberSaveable { mutableStateOf(Side.Details) }
    var height by remember { mutableStateOf(ROW * 3) }
    val density = LocalDensity.current
    Drawer(item.name, onClose, isWhole = true) { close ->
        val sides =
            listOf(Side.Details to stringResource(R.string.details), Side.Activity to stringResource(R.string.activity))
        OneOf(sides, side, Modifier.padding(20.dp, 4.dp, 20.dp, 12.dp)) { side = it }
        // The other side is as high as this one, so the drawer does not jump.
        if (side == Side.Activity) return@Drawer Activity(item, Modifier.heightIn(min = height))
        Column(Modifier.onSizeChanged { height = with(density) { it.height.toDp() } }) {
            if (!item.isFolder) {
                Picture(
                    item,
                    Modifier.fillMaxWidth().padding(20.dp, 4.dp, 20.dp, 12.dp).height(190.dp)
                        .background(Look.colours.panel, Look.control),
                    false,
                    Look.control
                )
            }
            val date = words.exactly(item.changedAt)
            Fact(
                stringResource(R.string.changed),
                item.changedBy?.let { stringResource(R.string.when_by, date, it) } ?: date
            )
            if (!item.isFolder) Fact(stringResource(R.string.size), words.size(item.bytes))
            Fact(stringResource(R.string.place), home?.first.orEmpty()) {
                home?.let { (_, place) -> close { raff.actions.toOpen.value = place } }
            }
            val tags = words.line(tagsOf(item), ", ").ifEmpty { stringResource(R.string.add) }
            Fact(stringResource(R.string.tags), tags) { close { ask(Question.Tags) } }
            if (mayShare) {
                Fact(stringResource(R.string.seen_by), seenBy(access.now))
                if (access.now.orEmpty().any { it.isLink }) {
                    Fact("", stringResource(R.string.copy_link)) { raff.actions.copyLink(item) }
                }
            }
            val check = when (item.scan) {
                Scan.clean -> Triple(R.string.check_clean, Icons.clean, Look.colours.second)

                Scan.infected -> Triple(R.string.check_virus, Icons.virus, Look.colours.danger)

                Scan.not_scannable -> Triple(R.string.check_impossible, Icons.notChecked, Look.colours.ink)

                else -> Triple(R.string.check_waiting, Icons.unchecked, Look.colours.ink)
                    .takeIf { LocalAccount.current.scansFiles }
            }
            if (check != null && !item.isFolder) {
                val (text, icon, ink) = check
                Fact(stringResource(R.string.virus_check), stringResource(text), icon, ink)
            }
            // Last, so nothing moves when they come.
            val count = versions.now?.size ?: 0
            if (count > 1) {
                Fact(stringResource(R.string.versions), pluralStringResource(R.plurals.versions_count, count, count)) {
                    close { ask(Question.Versions) }
                }
            }
            if (item.what == Kind.Picture) PhotoFacts(item)
        }
    }
}

/** The folder it is in, and how it is called. Without a network, nobody may know it. */
private suspend fun Raff.homeOf(item: Entry, mine: String, words: Resources): Pair<String, Place>? {
    // Whoever got only this file from somebody else cannot see where it is.
    val folder = item.folder ?: return words.getString(R.string.shared) to Place.Files(Lists.Shared)
    if (folder == mine) return words.getString(R.string.my_files) to Place.Mine
    return files.nameOf(folder)?.let { it to Place.Folder(folder, it) }
}

/** One line keeps its place also while its answer is on its way, so nothing jumps. */
@Composable
private fun Fact(
    name: String,
    value: String,
    @DrawableRes icon: Int? = null,
    ink: Color = Look.colours.ink,
    open: (() -> Unit)? = null
) {
    val modifier = (if (open == null) Modifier else Modifier.clickable(onClick = open)).fillMaxWidth()
        .semantics(mergeDescendants = true) {}.padding(20.dp, if (open == null) 7.dp else 12.dp)
    val colour = if (open == null) ink else Look.colours.accent
    val style = if (open == null) Look.body else Look.strong
    if (Look.isLarge) {
        Column(modifier) {
            if (name.isNotEmpty()) Text(name, color = Look.colours.mute, style = Look.body)
            Value(value, icon, colour, style)
        }
    } else {
        Row(modifier, Arrangement.spacedBy(16.dp)) {
            Text(name, Modifier.width(112.dp), Look.colours.mute, style = Look.body)
            Value(value, icon, colour, style)
        }
    }
}

@Composable
private fun Value(text: String, @DrawableRes icon: Int?, colour: Color, style: TextStyle) =
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (icon != null) Icon(painterResource(icon), null, Modifier.padding(top = 2.dp).size(18.dp), colour)
        Text(text, color = colour, style = style)
    }

@Composable
private fun seenBy(all: List<Access>?): String {
    if (all == null) return ""
    val me = LocalAccount.current.id
    val names = all.filter { it.person != me && !it.isLink }.map { it.name }.distinct()
    val isPublic = all.any { it.isLink }
    val locale = LocalConfiguration.current.locales[0]
    val people = when {
        names.isEmpty() -> if (isPublic) null else stringResource(R.string.only_you)
        names.size > 3 -> pluralStringResource(R.plurals.you_and_others, names.size, names.size)
        else -> ListFormatter.getInstance(locale).format(listOf(stringResource(R.string.you)) + names)
    }
    return listOfNotNull(stringResource(R.string.anyone_with_link).takeIf { isPublic }, people).joinToString("\n")
}

/** What the camera wrote into it. */
@Composable
private fun PhotoFacts(item: Entry) {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    val locale = LocalConfiguration.current.locales[0]
    val answer = remember(item.id, item.version) { raff.answers.photo(item.id, item.version) }
    LaunchedEffect(answer) { if (answer.now == null) answer.load() }
    val photo = answer.now ?: return
    photo.takenAt?.let { runCatching { LocalDateTime.parse(it) }.getOrNull() }?.let {
        val then = it.atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
        Fact(stringResource(R.string.photo_taken), words.exactly(then))
    }
    val number = remember(locale) { NumberFormat.getInstance(locale).apply { maximumFractionDigits = 1 } }
    val camera = listOfNotNull(
        photo.camera,
        words.line(
            photo.aperture?.let { "ƒ/${number.format(it)}" },
            photo.exposure?.takeIf { it > 0 }?.let {
                if (it < 0.5) "1/${(1 / it).roundToInt()} s" else "${number.format(it)} s"
            },
            photo.iso?.let { "ISO $it" },
            photo.focalLength?.let { "$it mm" }
        ).ifEmpty { null }
    )
    if (camera.isNotEmpty()) Fact(stringResource(R.string.photo_camera), camera.joinToString("\n"))
    val (width, height) = photo.width to photo.height
    if (width != null && height != null) Fact(stringResource(R.string.photo_size), "$width × $height")
    val place = photo.place ?: return
    val town = place.town?.let {
        val country = Locale.Builder().setRegion(it.country).build().getDisplayCountry(locale)
        val name = LocalWords.current.line(listOf(it.name, country), ", ")
        if (it.kilometres > 15) stringResource(R.string.photo_near, name) else name
    }
    // Only whoever wants to see every street asks another app for them.
    Fact(stringResource(R.string.photo_place), town ?: stringResource(R.string.photo_open_map)) {
        raff.actions.showOnMap(place.latitude, place.longitude)
    }
}
