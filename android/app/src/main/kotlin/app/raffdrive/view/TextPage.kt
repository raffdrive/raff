package app.raffdrive.view

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.files.endingOf
import app.raffdrive.files.isMarkdown
import app.raffdrive.net.contentOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Look
import java.io.IOException
import java.nio.charset.Charset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okio.buffer
import okio.source

/** Nobody reads more than this on a phone, and it is there at once. */
private const val MOST = 1_000_000

/** Words as they are, line by line, so also a long file scrolls without waiting. */
@Composable
fun TextPage(item: Entry, frame: Frame, isHere: Boolean, room: PaddingValues, marks: Marks? = null) {
    val raff = LocalContext.current.raff
    var lines by remember(item.version) { mutableStateOf<List<AnnotatedString>?>(null) }
    var marked by remember(item.version) { mutableStateOf<String?>(null) }
    var trouble by remember(item.version) { mutableStateOf<IOException?>(null) }
    var tries by remember { mutableIntStateOf(0) }
    val colours = Look.colours
    LaunchedEffect(item.version, tries, colours) {
        try {
            val text = withContext(Dispatchers.IO) { linesOf(read(raff, item)) }
            if (item.isMarkdown && item.bytes <= MOST) {
                marked = text.joinToString("\n")
            } else {
                lines = text.map(::AnnotatedString)
                lines = withContext(Dispatchers.Default) { coloured(text, endingOf(item.name), colours) } ?: lines
            }
        } catch (error: IOException) {
            trouble = error
        }
    }
    trouble?.let {
        return Failed(item, frame, it) {
            trouble = null
            tries += 1
        }
    }
    marked?.let { text ->
        Box(Modifier.pointerInput(isHere) { detectTapGestures { frame.hasBars = !frame.hasBars } }) {
            SelectionContainer { Marked(text, wider(room, 20), marks) }
        }
        return
    }
    val all = lines ?: return Waiting(null)
    val ink = Look.colours.ink
    val style = TextStyle(ink, 13.sp, fontFamily = FontFamily.Monospace, lineHeight = 20.sp)
    val directed = remember(style) { style.copy(textDirection = TextDirection.Content) }
    val list =
        rememberLazyListState(
            remember {
                marks?.let { all.indexOfFirst { line -> it.isIn(line.text) } } ?: 0
            }.coerceAtLeast(0)
        )
    val (pen, onPen) = Look.colours.gold to Look.colours.goldInk
    SelectionContainer(
        Modifier.pointerInput(isHere) { detectTapGestures { frame.hasBars = !frame.hasBars } }
    ) {
        LazyColumn(Modifier.fillMaxSize(), list, wider(room, 16)) {
            items(all) { Text(remember(it) { marks?.on(it, pen, onPen) ?: it }, style = directed) }
            if (item.bytes > MOST) {
                item {
                    val text = stringResource(R.string.text_more)
                    Text(text, Modifier.padding(vertical = 24.dp), ink, style = Look.strong)
                }
            }
        }
    }
}

private suspend fun read(raff: Raff, item: Entry): ByteArray {
    if (item.bytes <= MOST) return raff.copies.getOrOlder(item).readBytes()
    raff.copies.have(item)?.let { file ->
        return withContext(Dispatchers.IO) { file.source().buffer().use { it.readByteArray(MOST.toLong()) } }
    }
    val api = raff.login.api
    val request = api.request(api.contentOf(item.id, item.version)).header("Range", "bytes=0-${MOST - 1}").build()
    return api.send(request) { it.peekBody(MOST.toLong()).bytes() }
}

/** Nearly everything is UTF-8. Windows sometimes writes UTF-16, and says so in the first two bytes. */
fun linesOf(bytes: ByteArray): List<String> {
    val (first, second) = bytes.getOrElse(0) { 0 }.toInt() and 0xff to (bytes.getOrElse(1) { 0 }.toInt() and 0xff)
    val writing: Charset = when {
        first == 0xff && second == 0xfe -> Charsets.UTF_16LE
        first == 0xfe && second == 0xff -> Charsets.UTF_16BE
        else -> Charsets.UTF_8
    }
    // One endless line, as in many small JSON files, would be one endless piece of work.
    val text = String(bytes, writing).removePrefix("\uFEFF")
    return text.lineSequence().flatMap { if (it.isEmpty()) sequenceOf("") else it.chunkedSequence(2000) }.toList()
}

@Composable
fun wider(room: PaddingValues, more: Int): PaddingValues {
    val way = LocalLayoutDirection.current
    return PaddingValues(
        room.calculateStartPadding(way) + more.dp,
        room.calculateTopPadding() + more.dp,
        room.calculateEndPadding(way) + more.dp,
        room.calculateBottomPadding() + more.dp
    )
}
