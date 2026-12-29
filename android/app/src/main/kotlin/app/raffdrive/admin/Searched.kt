package app.raffdrive.admin

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.raffdrive.files.Again
import app.raffdrive.files.RowBones
import app.raffdrive.net.Answer
import app.raffdrive.ui.Field
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.YellowButton
import app.raffdrive.ui.belowAdd
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberListAtTop
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** A list that the server searches in, with a button for something new, like in the files. */
@Composable
fun <T : Any> Searched(
    search: String,
    add: String,
    onAdd: () -> Unit,
    find: (String) -> Answer<List<T>>,
    /** Below the list, if there is nothing or if there is more: with how many there are. */
    says: @Composable (Int) -> String,
    key: (T) -> Any,
    line: @Composable (T) -> Unit
) = Box(Modifier.fillMaxSize()) {
    Column { Lines(search, find, says, key, line) }
    YellowButton(add, Modifier.align(Alignment.BottomEnd).navigationBarsPadding(), onAdd)
}

@Composable
private fun <T : Any> Lines(
    search: String,
    find: (String) -> Answer<List<T>>,
    says: @Composable (Int) -> String,
    key: (T) -> Any,
    line: @Composable (T) -> Unit
) {
    val typed = rememberTextFieldState()
    // The lines stay until the answer for what somebody types now is there.
    var answer by remember { mutableStateOf(find("")) }
    LaunchedEffect(Unit) {
        snapshotFlow { typed.text.toString().trim() }.distinctUntilChanged().map(find).collectLatest {
            if (it !== answer) delay(200) // not for every letter
            it.load()
            answer = it
        }
    }
    Field(search, typed, Modifier.readable().padding(16.dp, 8.dp), icon = Icons.search)
    val lines = answer.now ?: return if (answer.trouble != null) {
        Again(answer)
    } else {
        Skeleton(Modifier.readable()) { Column { repeat(6) { RowBones(it) } } }
    }
    LazyColumn(Modifier.fillMaxSize(), rememberListAtTop(lines), belowAdd()) {
        items(lines.take(MOST), key) { Box(Modifier.animateItem().readable()) { line(it) } }
        if (lines.isEmpty() || lines.size >= MOST) {
            item("more") {
                Text(says(lines.size), Modifier.readable().padding(16.dp), Look.colours.mute, style = Look.body)
            }
        }
    }
}
