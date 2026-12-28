package app.raffdrive.files

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Scan
import app.raffdrive.login.LocalAccount
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.store.Listed
import app.raffdrive.ui.Bone
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mark
import app.raffdrive.ui.ROW
import app.raffdrive.ui.Words
import app.raffdrive.ui.asWritten
import app.raffdrive.view.LocalOpen

/** The heights that skeletons take too. */
val FOLDER_TILE = 60.dp
val PICTURE = 126.dp

/** What can be done with a line. */
class Doing(private val open: (Line) -> Unit, val more: ((Line) -> Unit)? = null, val picked: Picked? = null) {
    fun press(line: Line) = if (picked?.isOn == true) picked.turn(line) else open(line)

    fun has(line: Line) = picked != null && line.item.id in picked.ids
}

@Composable
private fun Name(item: Entry) = Text(
    item.name,
    color = Look.colours.ink,
    // Of a long name the middle goes, not the ending: that says what it is. With large letters nothing goes.
    overflow = when {
        Look.isLarge -> TextOverflow.Clip
        item.isFolder -> TextOverflow.Ellipsis
        else -> TextOverflow.MiddleEllipsis
    },
    maxLines = if (Look.isLarge) Int.MAX_VALUE else 1,
    style = Look.name.asWritten()
)

/** What stands below a name. A list also says where a file is, or who it is from. */
@Composable
private fun about(line: Line, list: Lists?, isShort: Boolean = false): String {
    val words = LocalWords.current
    val where = whereOf(line, list)
    return remember(line, words, where) {
        val date = dateOf(line, list, words)
        if (isShort) return@remember date
        // Of a folder it is only known on the page about storage.
        val size = words.size(line.item.bytes).takeIf { !line.item.isFolder || line.item.bytes > 0 }
        words.line(listOfNotNull(size, where, date), ", ")
    }
}

private fun dateOf(line: Line, list: Lists?, words: Words) =
    words.short(line.listed?.openedAt?.takeIf { list == Lists.Recent } ?: line.item.changedAt)

/** The folder that it is in, or who it is from. Nobody needs that inside of a folder. */
@Composable
private fun whereOf(line: Line, list: Lists?): String? {
    if (list == Lists.Shared) return line.listed?.sharedBy?.let { stringResource(R.string.from_name, it) }
    return line.listed?.folderName?.ifEmpty { stringResource(R.string.my_files) }
}

@Composable
private fun Where(line: Line, list: Lists?) {
    val where = whereOf(line, list) ?: return
    Text(where, color = Look.colours.mute, style = Look.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** On a tablet, what a phone says below the name stands in columns, easy to compare. */
@Composable
private fun Columns(line: Line, list: Lists?) {
    val words = LocalWords.current
    Row(Modifier.width(210.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) { Marks(line) }
    Text(dateOf(line, list, words), Modifier.width(120.dp), Look.colours.mute, style = Look.body, maxLines = 1)
    val size = if (line.item.isFolder && line.item.bytes == 0L) "" else words.size(line.item.bytes)
    val style = Look.body.copy(textAlign = TextAlign.End)
    Text(size, Modifier.width(90.dp), Look.colours.mute, style = style, maxLines = 1)
}

/** What is special about a file, if anything. */
@Composable
private fun Marks(line: Line, isShort: Boolean = false) {
    val item = line.item
    val isChecked = item.isFolder || item.scan != null
    if (item.scan == Scan.infected) {
        val text = stringResource(R.string.state_virus)
        Mark(Icons.virus, text, Look.colours.danger, text)
    } else if (!isChecked && LocalAccount.current.scansFiles) {
        val text = stringResource(R.string.state_checking)
        Mark(Icons.checking, text, text = text.takeIf { !isShort })
    } else if (item.scan == Scan.not_scannable) {
        val text = stringResource(R.string.state_not_checked)
        Mark(Icons.notChecked, text, text = text.takeIf { !isShort })
    }
    val tags = tagsOf(item)
    if (tags.isNotEmpty()) {
        val text = tags.first() + if (tags.size > 1) " +${tags.size - 1}" else ""
        Mark(Icons.tag, LocalWords.current.line(tags, ", "), text = text.takeIf { !isShort }, most = 96.dp)
    }
    if (line.listed?.list == Lists.Links.id) LinkMarks(line.listed)
    if (item.id in LocalHere.current) Mark(Icons.kept, stringResource(R.string.kept))
    if (item.isStarred) Mark(Icons.star, stringResource(R.string.state_starred))
    if (item.hasLink) Mark(Icons.link, stringResource(R.string.state_public))
    if (item.sharedWith > 0) {
        val count = item.sharedWith.toInt()
        Mark(Icons.shared, pluralStringResource(R.plurals.state_shared, count, count), text = "$count")
    }
}

/** What somebody needs for a public link, and how long it works. */
@Composable
private fun LinkMarks(link: Listed) {
    if (link.opened > 0) {
        val times = pluralStringResource(R.plurals.times, link.opened.toInt(), link.opened)
        Mark(Icons.look, stringResource(R.string.link_opened) + ": " + times, text = times)
    }
    if (link.hasPassword) Mark(Icons.password, stringResource(R.string.password))
    val end = link.expiresAt ?: return
    if (end < System.currentTimeMillis()) {
        val text = stringResource(R.string.link_expired)
        Mark(Icons.expired, text, Look.colours.danger, text)
    } else {
        val text = stringResource(R.string.link_until, LocalWords.current.short(end))
        Mark(Icons.expires, text, text = text)
    }
}

@Composable
private fun Second(line: Line, list: Lists?, isShort: Boolean = false) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        maxLines = if (Look.isLarge) Int.MAX_VALUE else 1,
        itemVerticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            about(line, list, isShort),
            Modifier.weight(1f, fill = false),
            Look.colours.mute,
            style = Look.small,
            maxLines = if (Look.isLarge) Int.MAX_VALUE else 1,
            overflow = TextOverflow.Ellipsis
        )
        Marks(line, isShort)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Modifier.pressable(line: Line, doing: Doing): Modifier {
    val isPicked = doing.has(line)
    val isOpen = LocalOpen.current == line.item.id
    return (if (isPicked || isOpen) background(Look.colours.selected) else this)
        .combinedClickable(onLongClick = doing.picked?.let { { it.turn(line) } }, onClick = { doing.press(line) })
        .semantics { if (isOpen || doing.picked?.isOn == true) selected = isPicked || isOpen }
}

/** Over the icon of what is picked. */
@Composable
fun BoxScope.Check() = Box(
    Modifier.matchParentSize().background(Look.colours.accent, Look.icon),
    Alignment.Center
) { Icon(painterResource(Icons.check), null, Modifier.size(24.dp), Look.colours.paper) }

@Composable
private fun More(line: Line, doing: Doing) {
    if (doing.more == null) return
    if (doing.picked?.isOn == true) {
        Spacer(Modifier.size(48.dp))
    } else {
        IconButton(Icons.more, stringResource(R.string.more, line.item.name)) { doing.more(line) }
    }
}

/** A line of the list. */
@Composable
fun FileRow(
    line: Line,
    list: Lists?,
    doing: Doing,
    modifier: Modifier = Modifier,
    /** What is written in it around the words of a search. Every second piece is one of them. */
    around: List<String>? = null
) {
    Box(modifier.pressable(line, doing)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = ROW).padding(start = 16.dp, top = 8.dp, bottom = 8.dp, end = 4.dp),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterVertically
        ) {
            Box {
                Picture(line.item, Modifier.size(42.dp))
                if (doing.has(line)) Check()
            }
            val isWide = Look.room.width >= 1000.dp && !Look.isLarge
            Column(Modifier.weight(1f)) {
                Name(line.item)
                if (!isWide) Second(line, list) else Where(line, list)
                if (around != null) Around(around)
            }
            if (isWide) Columns(line, list)
            More(line, doing)
        }
        HorizontalDivider(Modifier.align(Alignment.BottomEnd).padding(start = 72.dp), color = Look.colours.line)
    }
}

@Composable
private fun Around(pieces: List<String>) {
    val ink = Look.colours.ink
    val text = remember(pieces, ink) {
        buildAnnotatedString {
            pieces.forEachIndexed { index, piece ->
                if (index % 2 == 0) {
                    append(piece)
                } else {
                    withStyle(SpanStyle(ink, fontWeight = FontWeight.SemiBold)) { append(piece) }
                }
            }
        }
    }
    val style = Look.small.asWritten()
    Text(
        text,
        Modifier.fillMaxWidth().padding(top = 2.dp),
        Look.colours.mute,
        style = style,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis
    )
}

/** Folders are small cards that are all alike, files show what is in them. */
@Composable
fun FileTile(line: Line, list: Lists?, doing: Doing, modifier: Modifier = Modifier) {
    val item = line.item
    Column(modifier.clip(Look.control).pressable(line, doing)) {
        if (!item.isFolder) {
            Box(
                Modifier.fillMaxWidth().height(PICTURE).clip(Look.control).background(Look.colours.panel)
                    .border(1.dp, Look.colours.line, Look.control),
                Alignment.Center
            ) {
                if (item.hasSmall) {
                    // The line around it: a white page on white paper would look like nothing.
                    Picture(item, Modifier.fillMaxSize().padding(1.dp), false, Look.control)
                } else {
                    Box {
                        FileIcon(item, Modifier.size(56.dp))
                        if (doing.has(line)) Check()
                    }
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().heightIn(min = FOLDER_TILE).padding(start = 4.dp),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterVertically
        ) {
            if (item.isFolder || item.hasSmall) {
                Box {
                    FileIcon(item, Modifier.size(if (item.isFolder) 32.dp else 26.dp))
                    if (doing.has(line)) Check()
                }
            }
            Column(Modifier.weight(1f)) {
                Name(item)
                Second(line, list, isShort = true)
            }
            // The button is as big as always, but reaches over the edge: names need the room.
            Box(Modifier.width(28.dp), Alignment.Center) { Box(Modifier.requiredWidth(48.dp)) { More(line, doing) } }
        }
    }
}

private val widths = listOf(0.56f, 0.72f, 0.44f, 0.64f, 0.8f, 0.5f, 0.68f, 0.6f, 0.76f, 0.52f)

/** A row that is still on its way. */
@Composable
fun RowBones(number: Int) {
    Row(
        Modifier.fillMaxWidth().height(ROW).padding(horizontal = 16.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically
    ) {
        Bone(Modifier.size(42.dp))
        Column(Modifier.weight(1f), Arrangement.spacedBy(9.dp)) {
            Bone(Modifier.fillMaxWidth(widths[number % widths.size]).height(13.dp))
            Bone(Modifier.size(96.dp, 9.dp))
        }
    }
}

@Composable
fun TileBones(number: Int, modifier: Modifier = Modifier) {
    Column(modifier) {
        Bone(Modifier.fillMaxWidth().height(PICTURE), Look.control)
        Row(
            Modifier.height(FOLDER_TILE).padding(start = 4.dp),
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically
        ) {
            Bone(Modifier.size(26.dp))
            Bone(Modifier.fillMaxWidth(widths[number % widths.size]).height(13.dp))
        }
    }
}
