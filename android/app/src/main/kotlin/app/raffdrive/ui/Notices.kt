package app.raffdrive.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow

/** One short sentence about what just happened, sometimes with a way back. */
class Notice(val text: String, val action: String? = null, val act: () -> Unit = {})

class Notices {
    val now = MutableStateFlow<Notice?>(null)

    fun tell(text: String, action: String? = null, act: () -> Unit = {}) {
        now.value = Notice(text, action, act)
    }
}

@Composable
fun NoticeLine(notices: Notices, modifier: Modifier = Modifier) {
    val now by notices.now.collectAsStateWithLifecycle()
    val notice = now ?: return
    LaunchedEffect(notice) {
        delay(if (notice.action == null) 5000 else 8000)
        notices.now.compareAndSet(notice, null)
    }
    Row(
        modifier.padding(12.dp).fillMaxWidth().background(Look.colours.ink, Look.control).heightIn(min = 52.dp)
            .padding(start = 16.dp, end = 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically
    ) {
        Text(notice.text, Modifier.weight(1f).padding(vertical = 10.dp), Look.colours.paper, style = Look.body)
        if (notice.action != null) {
            Button(notice.action, look = ButtonLook.OnDark) {
                notices.now.value = null
                notice.act()
            }
        }
    }
}
