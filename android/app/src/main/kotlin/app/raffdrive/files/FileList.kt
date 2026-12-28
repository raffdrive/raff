@file:OptIn(ExperimentalMaterial3Api::class, FlowPreview::class)

package app.raffdrive.files

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.store.Line
import app.raffdrive.ui.Button
import app.raffdrive.ui.Choices
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Sort
import app.raffdrive.ui.WordButton
import app.raffdrive.ui.Words
import app.raffdrive.ui.breathing
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/** Folders first, always. By name they come sorted from the phone's own copy. */
fun sorted(lines: List<Line>, by: Sort): List<Line> = when (by) {
    Sort.Name -> lines
    Sort.Newest -> lines.sortedWith(compareBy<Line> { !it.item.isFolder }.thenByDescending { it.item.changedAt })
    Sort.Oldest -> lines.sortedWith(compareBy<Line> { !it.item.isFolder }.thenBy { it.item.changedAt })
    Sort.Largest -> lines.sortedWith(compareBy<Line> { !it.item.isFolder }.thenByDescending { it.item.bytes })
}

/** Something that stands above the lines and scrolls away with them. */
fun LazyGridScope.whole(key: String, content: @Composable () -> Unit) =
    item(key, { GridItemSpan(maxLineSpan) }, key) { content() }

/**
 * The files of a folder or a list, as lines or as tiles. As long as nothing is known it is a
 * skeleton, and everything around it is there already.
 */
@Composable
fun FileList(
    listing: Listing?,
    choices: Choices,
    doing: Doing,
    onRefresh: suspend () -> Unit,
    empty: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    list: Lists? = null,
    trouble: String? = null,
    /** Above the lines, instead of how they are sorted. */
    heading: (@Composable RowScope.() -> Unit)? = null,
    above: LazyGridScope.() -> Unit = {}
) {
    val scope = rememberCoroutineScope()
    val files = LocalContext.current.raff.files
    val grid = rememberLazyGridState()
    var isRefreshing by remember { mutableStateOf(false) }
    val lines = listing?.lines
    val hasHead = heading == null
    val isSorted = list == null || list == Lists.Shared

    // Folders that somebody can see now, they may open next.
    val folders = remember(lines) { lines.orEmpty().filter { it.item.isFolder }.map { it.item.id }.toSet() }
    LaunchedEffect(folders) {
        snapshotFlow { grid.layoutInfo.visibleItemsInfo.mapNotNull { it.key as? String } }
            .distinctUntilChanged().debounce(300)
            .collect { seen -> files.inBackground { files.prepare(seen.filter { it in folders }) } }
    }

    val pull = rememberPullToRefreshState()
    PullToRefreshBox(
        isRefreshing,
        {
            isRefreshing = true
            scope.launch {
                try {
                    onRefresh()
                } finally {
                    isRefreshing = false
                }
            }
        },
        modifier.fillMaxSize(),
        pull,
        indicator = {
            // The same tiles as for uploads: they fill while somebody pulls, and breathe while it asks.
            if (isRefreshing || pull.distanceFraction > 0) {
                Mosaic(Modifier.fillMaxWidth().padding(16.dp, 6.dp).breathing(isRefreshing, 1f)) {
                    if (isRefreshing) 1f else pull.distanceFraction
                }
            }
        }
    ) {
        BoxWithConstraints(
            Modifier.offset { IntOffset(0, (pull.distanceFraction.coerceAtMost(1.5f) * 20.dp.toPx()).toInt()) }
        ) {
            // Folders are wider than files. Both share one grid, so it has as many columns as fit both.
            val scale = if (Look.isLarge) LocalDensity.current.fontScale else 1f
            val least = if (Look.isLarge) 1 else 2
            fun fit(width: Dp) = (maxWidth / (width * scale)).toInt().coerceAtLeast(least)
            val across = if (choices.isTiles) Across(fit(220.dp), fit(190.dp)) else Across(1, 1)
            LazyVerticalGrid(
                GridCells.Fixed(across.all),
                Modifier.fillMaxSize(),
                grid,
                // The last line can be moved away from under the yellow button.
                PaddingValues(
                    start = if (choices.isTiles) 4.dp else 0.dp,
                    end = if (choices.isTiles) 4.dp else 0.dp,
                    bottom = 88.dp
                )
            ) {
                above()
                if (heading != null) {
                    whole("heading") {
                        Row(Modifier.fillMaxWidth(), Arrangement.Start, Alignment.CenterVertically, heading)
                    }
                }
                when {
                    lines == null && trouble != null -> whole("trouble") {
                        Nothing(trouble, null, isTrouble = true) {
                            Button(stringResource(R.string.try_again)) { scope.launch { onRefresh() } }
                        }
                    }

                    lines == null -> whole("bones") { Bones(choices, across.files) }

                    lines.isEmpty() && listing.isWhole -> whole("empty") { empty() }

                    else -> {
                        if (hasHead) whole("head") { Head(choices, isSorted) }
                        val first = lines.indexOfFirst { !it.item.isFolder }.let { if (it < 0) lines.size else it }
                        these(lines.subList(0, first), choices.isTiles, across.all / across.folders, list, doing)
                        // Files begin on a line of their own.
                        if (choices.isTiles && first in 1..<lines.size) whole("files") { Spacer(Modifier.height(8.dp)) }
                        these(lines.subList(first, lines.size), choices.isTiles, across.all / across.files, list, doing)
                        // The rest of a long folder is on its way.
                        if (!listing.isWhole) whole("more") { Bones(choices, across.files, 3) }
                    }
                }
            }
            val words = LocalWords.current
            val byId = remember(lines) { lines.orEmpty().associateBy { it.item.id } }
            // Out of the way of the yellow button.
            Handle(grid, 88.dp) { key -> byId[key]?.let { placeOf(it, choices.sort.takeIf { _ -> isSorted }, words) } }
        }
    }
}

/** So many folders and so many files are side by side, and so many columns has a grid that fits both. */
private class Across(val folders: Int, val files: Int) {
    val all = generateSequence(folders) { it + folders }.first { it % files == 0 }
}

private fun LazyGridScope.these(lines: List<Line>, isTiles: Boolean, width: Int, list: Lists?, doing: Doing) =
    items(lines, { it.item.id }, { GridItemSpan(width) }, contentType = { isTiles to it.item.isFolder }) { line ->
        if (isTiles) {
            FileTile(line, list, doing, Modifier.animateItem().padding(horizontal = 6.dp))
        } else {
            FileRow(line, list, doing, Modifier.animateItem())
        }
    }

@Composable
private fun Bones(choices: Choices, across: Int, rows: Int = 10) {
    Skeleton {
        Column {
            repeat(rows) { row ->
                if (choices.isTiles) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), Arrangement.spacedBy(12.dp)) {
                        repeat(across) { TileBones(row * across + it, Modifier.weight(1f)) }
                    }
                } else {
                    RowBones(row)
                }
            }
        }
    }
}

/** Where in the list this is, as short as it can be: `M`, `21 Dec`, `2.4 MB`. */
private fun placeOf(line: Line, by: Sort?, words: Words) = when (by) {
    Sort.Name -> line.item.name.trimStart().codePoints().limit(1).toArray().let { String(it, 0, it.size) }.uppercase()
    Sort.Largest -> words.size(line.item.bytes)
    else -> words.short(line.listed?.openedAt?.takeIf { by == null } ?: line.item.changedAt)
}

/** How the list is sorted, and the one button that changes how it looks. */
@Composable
private fun Head(choices: Choices, isSorted: Boolean) {
    val store = LocalContext.current.raff.choices
    var isOpen by rememberSaveable { mutableStateOf(false) }
    val names = mapOf(
        Sort.Name to R.string.sort_name,
        Sort.Newest to R.string.sort_newest,
        Sort.Oldest to R.string.sort_oldest,
        Sort.Largest to R.string.sort_largest
    )
    val sides = if (choices.isTiles) 0.dp else 4.dp
    Row(
        Modifier.fillMaxWidth().padding(horizontal = sides),
        Arrangement.SpaceBetween,
        Alignment.CenterVertically
    ) {
        if (isSorted) {
            WordButton(stringResource(names.getValue(choices.sort)), stringResource(R.string.sort_by)) { isOpen = true }
        } else {
            Box(Modifier)
        }
        val other = stringResource(if (choices.isTiles) R.string.view_list else R.string.view_tiles)
        IconButton(if (choices.isTiles) Icons.list else Icons.tiles, other, tint = Look.colours.softInk) {
            store.change { it.copy(isTiles = !it.isTiles) }
        }
    }
    if (isOpen) {
        Drawer(stringResource(R.string.sort_by), { isOpen = false }) { close ->
            for ((sort, name) in names) {
                DrawerItem(sortIcon(sort), stringResource(name), isChosen = sort == choices.sort) {
                    close { store.change { it.copy(sort = sort) } }
                }
            }
        }
    }
}

private fun sortIcon(sort: Sort) = when (sort) {
    Sort.Name -> Icons.byName
    Sort.Newest -> Icons.newest
    Sort.Oldest -> Icons.oldest
    Sort.Largest -> Icons.largest
}

/** Instead of a list: nothing here, and why. */
@Composable
fun Nothing(title: String, text: String?, isTrouble: Boolean = false, action: (@Composable () -> Unit)? = null) {
    Column(
        Modifier.fillMaxWidth().heightIn(min = 380.dp).padding(24.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally
    ) {
        val mode = Modifier.widthIn(max = 340.dp).semantics {
            if (isTrouble) liveRegion = LiveRegionMode.Assertive else heading()
        }
        val style = if (isTrouble) Look.body else Look.subtitle
        Text(title, mode, Look.colours.ink, style = style, textAlign = TextAlign.Center)
        if (text != null) {
            Text(
                text,
                Modifier.widthIn(max = 340.dp),
                Look.colours.mute,
                style = Look.body,
                textAlign = TextAlign.Center
            )
        }
        if (action != null) Box(Modifier.padding(top = 12.dp)) { action() }
    }
}
