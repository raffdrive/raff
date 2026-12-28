package app.raffdrive.admin

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.raffdrive.files.Again
import app.raffdrive.files.RowBones
import app.raffdrive.net.Answer
import app.raffdrive.ui.Field
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.readable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** A list that the server searches in, with a button for one more. */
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
    Row(
        Modifier.readable().padding(16.dp, 8.dp),
        Arrangement.spacedBy(10.dp),
        Alignment.Bottom
    ) {
        Field(search, typed, Modifier.weight(1f))
        AddSquare(add, onAdd)
    }
    val lines = answer.now ?: return if (answer.trouble != null) {
        Again(answer)
    } else {
        Skeleton(Modifier.readable()) { androidx.compose.foundation.layout.Column { repeat(6) { RowBones(it) } } }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
        items(lines.take(MOST), key) { Box(Modifier.animateItem().readable()) { line(it) } }
        if (lines.isEmpty() || lines.size >= MOST) {
            item("more") {
                Text(says(lines.size), Modifier.readable().padding(16.dp), Look.colours.mute, style = Look.body)
            }
        }
    }
}

/** The one main button beside a field, as high as the field. Its name is what a screen reader says. */
@Composable
fun AddSquare(name: String, onClick: () -> Unit) = Box(
    Modifier.size(56.dp).clip(Look.control).background(Look.colours.button)
        .clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = name },
    Alignment.Center
) { Icon(painterResource(Icons.add), null, Modifier.size(22.dp), Look.colours.buttonInk) }
