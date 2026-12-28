package app.raffdrive.files

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.raffdrive.store.Line

/** The lines that somebody picked, to do something with all of them. A long press picks the first one. */
@Stable
class Picked {
    var ids by mutableStateOf(emptySet<String>())
        private set
    val isOn get() = ids.isNotEmpty()

    fun turn(line: Line) = turn(line.item.id)

    fun turn(id: String) {
        ids = if (id in ids) ids - id else ids + id
    }

    fun take(lines: List<Line>) {
        ids = lines.mapTo(HashSet()) { it.item.id }
    }

    fun clear() {
        ids = emptySet()
    }
}
