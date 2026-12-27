package app.raffdrive.files

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Scan
import app.raffdrive.login.LocalAccount
import app.raffdrive.store.Entry
import app.raffdrive.store.Line
import app.raffdrive.ui.Bone
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mark

/** The heights that skeletons take too. With large letters a row gets higher. */
val ROW = 66.dp
val FOLDER_TILE = 60.dp
val PICTURE = 126.dp

/** What can be done with a line. */
class Doing(val open: (Line) -> Unit, val more: ((Line) -> Unit)?)

@Composable
private fun Name(item: Entry) = Text(
    item.name,
    color = Look.colours.ink,
    // Of a long name the middle goes, not the ending: that says what it is.
    overflow = if (item.isFolder) TextOverflow.Ellipsis else TextOverflow.MiddleEllipsis,
    maxLines = 1,
    style = Look.name.copy(textDirection = TextDirection.Content)
)

/** What stands below a name. A list also says where a file is, or who it is from. */
@Composable
private fun about(line: Line, list: Lists?, isShort: Boolean = false): String {
    val words = LocalWords.current
    val myFiles = stringResource(R.string.my_files)
    val from = line.listed?.sharedBy?.takeIf { list == Lists.Shared }?.let { stringResource(R.string.from_name, it) }
    return remember(line, words) {
        val item = line.item
        val date = words.short(line.listed?.openedAt?.takeIf { list == Lists.Recent } ?: item.changedAt)
        if (isShort) return@remember date
        val home = line.listed?.folderName?.takeIf { list != Lists.Shared }?.ifEmpty { myFiles }
        listOfNotNull(words.size(item.bytes).takeIf { !item.isFolder }, from, home, date).joinToString(", ")
    }
}

/** What is special about a file, if anything. */
@Composable
private fun Marks(item: Entry, isShort: Boolean = false) {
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
    if (item.isStarred) Mark(Icons.star, stringResource(R.string.state_starred))
    if (item.hasLink) Mark(Icons.link, stringResource(R.string.state_public))
    if (item.sharedWith > 0) {
        val count = item.sharedWith.toInt()
        Mark(Icons.shared, pluralStringResource(R.plurals.state_shared, count, count), text = "$count")
    }
}

@Composable
private fun Second(line: Line, list: Lists?, isShort: Boolean = false) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            about(line, list, isShort),
            Modifier.weight(1f, fill = false),
            Look.colours.mute,
            style = Look.small,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Marks(line.item, isShort)
    }
}

@OptIn(ExperimentalFoundationApi::class)
private fun Modifier.pressable(line: Line, doing: Doing) =
    combinedClickable(onLongClick = doing.more?.let { { it(line) } }, onClick = { doing.open(line) })

@Composable
private fun More(line: Line, doing: Doing) {
    if (doing.more != null) {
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
            Picture(line.item, Modifier.size(42.dp))
            Column(Modifier.weight(1f)) {
                Name(line.item)
                Second(line, list)
                if (around != null) Around(around)
            }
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
    val style = Look.small.copy(textDirection = TextDirection.Content)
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
                Modifier.fillMaxWidth().height(PICTURE).clip(Look.control).background(Look.colours.panel),
                Alignment.Center
            ) {
                if (item.hasSmall) {
                    Picture(item, Modifier.fillMaxWidth().height(PICTURE), false, Look.control)
                } else {
                    FileIcon(item, Modifier.size(56.dp))
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().heightIn(min = FOLDER_TILE).padding(start = 4.dp),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterVertically
        ) {
            FileIcon(item, Modifier.size(if (item.isFolder) 32.dp else 26.dp))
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
