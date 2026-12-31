package app.raffdrive.ui

import androidx.compose.animation.core.animateIntAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** One short sentence about what just happened, sometimes with a way back. */
class Notice(
    val text: String,
    val action: String? = null,
    /** It stays, with tiles that breathe, until something else is said. */
    val isGoingOn: Boolean = false,
    val act: () -> Unit = {}
)

class Notices {
    val now = MutableStateFlow<Notice?>(null)

    /** In pixels, as long as there is one. */
    var height by mutableIntStateOf(0)

    fun tell(text: String, action: String? = null, act: () -> Unit = {}) {
        now.value = Notice(text, action, act = act)
    }

    /**
     * Says what goes on, as long as it does. Most of the time it takes no moment at all, and then
     * nobody has to read about it.
     */
    suspend fun <T> tellWhile(text: () -> String, work: suspend () -> T): T = coroutineScope {
        var mine: Notice? = null
        val telling = launch {
            while (true) {
                delay(500)
                val seen = now.value
                // Something else was said meanwhile. It has its time first.
                if (seen != null && (seen !== mine || seen.text == text())) continue
                val new = Notice(text(), isGoingOn = true)
                if (now.compareAndSet(seen, new)) mine = new
            }
        }
        try {
            work()
        } finally {
            telling.cancelAndJoin()
            mine?.let { now.compareAndSet(it, null) }
        }
    }
}

/** Goes up while there is a notice, so neither of them covers the other. */
@Composable
fun Modifier.above(notices: Notices): Modifier {
    val now by notices.now.collectAsStateWithLifecycle()
    val up by animateIntAsState(if (now == null) 0 else notices.height, label = "up")
    return offset { IntOffset(0, -up) }
}

@Composable
fun NoticeLine(notices: Notices, modifier: Modifier = Modifier) {
    val now by notices.now.collectAsStateWithLifecycle()
    val notice = now ?: return
    LaunchedEffect(notice) {
        if (notice.isGoingOn) return@LaunchedEffect
        delay(if (notice.action == null) 5000 else 8000)
        notices.now.compareAndSet(notice, null)
    }
    Row(
        modifier.onSizeChanged {
            notices.height = it.height
        }.padding(12.dp).fillMaxWidth().background(Look.colours.ink, Look.control).heightIn(min = 52.dp)
            .padding(start = 16.dp, end = 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(vertical = 10.dp), Arrangement.spacedBy(8.dp)) {
            Text(notice.text, color = Look.colours.paper, style = Look.body)
            val room = Modifier.fillMaxWidth().padding(end = 12.dp)
            if (notice.isGoingOn) Mosaic(room.breathing(), isOnInk = true) { 1f }
        }
        if (notice.action != null) {
            Button(notice.action, look = ButtonLook.OnInk) {
                notices.now.value = null
                notice.act()
            }
        }
    }
}
