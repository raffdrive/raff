package app.raffdrive.view

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Table
import app.raffdrive.api.models.TableColumn
import app.raffdrive.net.Refused
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Bone
import app.raffdrive.ui.Look
import app.raffdrive.ui.OnDark
import app.raffdrive.ui.Skeleton
import java.io.IOException
import kotlin.math.max

/** The sheets of a table, to look at. Every value looks as the file says. */
@Composable
fun TablePage(item: Entry, frame: Frame, isHere: Boolean, room: PaddingValues, marks: Marks? = null) {
    val answers = LocalContext.current.raff.answers
    var sheet by remember(item.version) { mutableIntStateOf(0) }
    var known by remember(item.version) { mutableStateOf<Table?>(null) }
    var trouble by remember(item.version) { mutableStateOf<IOException?>(null) }
    var tries by remember { mutableIntStateOf(0) }
    var password by remember(item.version) { mutableStateOf<String?>(null) }
    // Below it stands all of the value that somebody pressed.
    var chosen by remember(known) { mutableStateOf(known?.cellWith(marks)) }
    // Which sheet a search meant, only the sheets themselves know.
    var isLooking by remember(item.version) { mutableStateOf(marks != null) }
    LaunchedEffect(known) {
        val table = known ?: return@LaunchedEffect
        if (!isLooking) return@LaunchedEffect
        val hasNext = chosen == null && table.sheet + 1 < table.sheets.size
        isLooking = hasNext
        if (hasNext) {
            sheet = table.sheet + 1
        } else if (chosen == null) {
            sheet = 0
        }
    }
    if (isHere) {
        // A press chooses a value here, so the bars stay.
        LaunchedEffect(Unit) { frame.hasBars = true }
        LaunchedEffect(item.version, sheet, tries) {
            if (known?.sheet == sheet) return@LaunchedEffect
            try {
                known = answers.table(item.id, item.version, sheet, password)
                trouble = null
            } catch (error: IOException) {
                trouble = if (error is Refused) error.of(password) else error
            }
        }
    }
    trouble?.let {
        if (it is Locked) {
            return Unlock(it) { typed ->
                password = typed
                tries += 1
            }
        }
        return Failed(item, frame, it) {
            trouble = null
            tries += 1
        }
    }
    OnDark {
        Column(Modifier.fillMaxSize().padding(room)) {
            val table = known
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    table == null || table.sheet != sheet || (isLooking && chosen == null) -> Skeleton { TableBones() }

                    table.columns.isEmpty() -> Text(
                        stringResource(R.string.table_empty),
                        Modifier.align(Alignment.Center),
                        Look.colours.mute,
                        style = Look.body
                    )

                    // Like every table program, from left to right. What is in it finds its own way.
                    else -> CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                        Grid(table, chosen) { chosen = it }
                    }
                }
            }
            chosen?.let { Chosen(table?.valueAt(it).orEmpty()) }
            if (table != null && table.sheets.size > 1) {
                Sheets(table.sheets, sheet) {
                    isLooking = false
                    sheet = it
                }
            }
        }
    }
}

private data class Cell(val row: Int, val column: Int)

private fun Table.valueAt(it: Cell) = rows.getOrNull(it.row)?.getOrNull(it.column).orEmpty()

private fun Table.cellWith(marks: Marks?): Cell? {
    if (marks == null) return null
    rows.forEachIndexed { row, values ->
        val column = values.indexOfFirst { marks.isIn(it) }
        if (column >= 0) return Cell(row, column)
    }
    return null
}

/** 0 is "A", 25 is "Z", 26 is "AA", as in every table program. */
fun lettersOf(column: Int): String =
    (if (column < 26) "" else lettersOf(column / 26 - 1)) + ('A' + column % 26)

/** No phone can lay out something wider, and nobody goes there with a finger. */
private const val WIDEST = 200_000f

/** Where each column begins, and where the last one ends. A long text never takes all the room. */
fun placesOf(columns: List<TableColumn>, room: Dp, density: Density): List<Int> = with(density) {
    val most = max(128f, room.value * 0.6f)
    val ends = columns.runningFold(0f) { end, column ->
        end + (column.width * 7f + 20f).coerceIn(52f, most) * fontScale.coerceAtLeast(1f) * this.density
    }
    ends.takeWhile { it < WIDEST }.map { it.toInt() }
}

@Composable
private fun Grid(table: Table, chosen: Cell?, choose: (Cell) -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val across = rememberScrollState()
    val places = remember(table, maxWidth, density) { placesOf(table.columns, maxWidth, density) }
    val large = density.fontScale.coerceAtLeast(1f)
    val height = 36.dp * large
    val side = (table.rows.size.toString().length * 8 + 16).dp * large
    // The names of the columns stand above them all the time, and not a second time as the first line.
    val first = if (table.hasHead) 1 else 0
    val wide = constraints.maxWidth
    // Only what somebody can see is there, so also a table with a thousand columns moves quickly.
    val seen by remember(places) {
        derivedStateOf {
            val from = places.indexOfLast { it <= across.value }.coerceAtLeast(0)
            val to = places.indexOfFirst { it >= across.value + wide }.let { if (it < 0) places.lastIndex else it }
            from..<to
        }
    }
    val line = Look.colours.line
    // What a search found is chosen from the beginning.
    val start = remember(table) { chosen }
    val list = rememberLazyListState(((start?.row ?: 0) - first).coerceAtLeast(0))
    LaunchedEffect(table) {
        val place = places.getOrNull(start?.column ?: return@LaunchedEffect) ?: return@LaunchedEffect
        if (place > wide / 2) across.scrollTo(place - wide / 4)
    }

    @Composable
    fun Line(number: String, isHead: Boolean, values: @Composable (Int, Modifier) -> Unit) {
        Box(Modifier.fillMaxWidth().height(height).background(if (isHead) Look.colours.panel else Look.colours.night)) {
            Row(Modifier.padding(start = side)) {
                Spacer(Modifier.width(with(density) { places[seen.first].toDp() }))
                for (column in seen) {
                    val width = with(density) { (places[column + 1] - places[column]).toDp() }
                    values(column, Modifier.width(width).height(height).edge(line))
                }
            }
            Box(
                Modifier.stays(across).width(side).height(height).background(Look.colours.panel).edge(line)
                    .padding(horizontal = 6.dp),
                Alignment.CenterEnd
            ) { Text(number, color = Look.colours.mute, style = Look.small, maxLines = 1) }
        }
    }
    Box(Modifier.fillMaxSize().horizontalScroll(across)) {
        LazyColumn(Modifier.width(side + with(density) { places.last().toDp() }), list) {
            stickyHeader(contentType = 0) {
                Line("", true) { column, modifier ->
                    val name = if (table.hasHead) table.rows[0].getOrNull(column).orEmpty() else lettersOf(column)
                    Value(name, modifier, table.columns[column].isNumber && table.hasHead, isHead = true)
                }
            }
            items(table.rows.size - first, contentType = { 1 }) { index ->
                val row = index + first
                Line("${row + 1}", false) { column, modifier ->
                    val cell = Cell(row, column)
                    val isIt = cell == chosen
                    val back = if (isIt) Modifier.background(Look.colours.selected) else Modifier
                    val press by rememberUpdatedState(choose)
                    Value(
                        table.valueAt(cell),
                        modifier.then(back).clickable { press(cell) },
                        table.columns[column].isNumber
                    )
                }
            }
            if (table.isCut) {
                item(contentType = 2) {
                    val text = stringResource(R.string.table_more, table.rows.size - first)
                    val room = Modifier.stays(across).widthIn(max = this@BoxWithConstraints.maxWidth).padding(16.dp)
                    Text(text, room, Look.colours.mute, style = Look.body)
                }
            }
        }
    }
}

/** It stands at the same side of the screen, wherever the table goes. */
private fun Modifier.stays(across: ScrollState) = offset { IntOffset(across.value, 0) }

private fun Modifier.edge(ink: Color) = drawBehind {
    drawLine(ink, Offset(size.width, 0f), Offset(size.width, size.height))
    drawLine(ink, Offset(0f, size.height), Offset(size.width, size.height))
}

@Composable
private fun Value(text: String, modifier: Modifier, isNumber: Boolean, isHead: Boolean = false) = Box(
    modifier.padding(horizontal = 8.dp),
    if (isNumber) Alignment.CenterEnd else Alignment.CenterStart
) {
    Text(
        text,
        color = Look.colours.ink,
        style = Look.small,
        fontWeight = if (isHead) FontWeight.SemiBold else null,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis
    )
}

@Composable
private fun Chosen(text: String) {
    val room = Modifier.fillMaxWidth().background(Look.colours.panel).heightIn(min = 48.dp, max = 132.dp)
        .verticalScroll(rememberScrollState()).padding(16.dp, 12.dp)
        .semantics { liveRegion = LiveRegionMode.Polite }
    Box(room, Alignment.CenterStart) {
        SelectionContainer { Text(text, color = Look.colours.ink, style = Look.body) }
    }
}

@Composable
private fun Sheets(names: List<String>, now: Int, choose: (Int) -> Unit) = Row(
    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp).selectableGroup(),
    Arrangement.spacedBy(4.dp)
) {
    names.forEachIndexed { index, name ->
        val isIt = index == now
        Box(
            Modifier.heightIn(min = 48.dp).widthIn(max = 240.dp).padding(vertical = 4.dp).clip(Look.control)
                .background(if (isIt) Look.colours.selected else Color.Transparent)
                .selectable(isIt, role = Role.Tab) { choose(index) }.padding(horizontal = 14.dp),
            Alignment.Center
        ) {
            Text(
                name,
                color = if (isIt) Look.colours.ink else Look.colours.mute,
                style = if (isIt) Look.strong else Look.body,
                textAlign = TextAlign.Center,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
    }
}

/** The lines of a table are there at once, only its values are still on their way. */
@Composable
private fun TableBones() = Column(Modifier.fillMaxSize().clearAndSetSemantics {}) {
    repeat(14) { row ->
        val back = if (row == 0) Look.colours.panel else Look.colours.night
        Row(
            Modifier.fillMaxWidth().height(36.dp).background(back).edge(Look.colours.line)
                .padding(start = 52.dp, end = 16.dp),
            Arrangement.spacedBy(24.dp),
            Alignment.CenterVertically
        ) { for (part in listOf(0.7f, 0.5f, 0.6f)) Bone(Modifier.weight(part).height(11.dp)) }
    }
}
