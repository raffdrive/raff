package app.raffdrive.going

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.store.Step
import app.raffdrive.ui.Button
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import kotlinx.coroutines.delay

/** One of the files on their way, and how it is with it. */
data class OneGoing(val name: String, val step: Step, val why: String?) {
    private val word
        get() = when (step) {
            Step.Failed -> R.string.step_failed
            Step.Sending -> R.string.step_now
            Step.Done -> R.string.step_done
            Step.Same -> R.string.upload_nothing
            Step.Skipped -> R.string.step_skipped
            else -> R.string.step_waiting
        }

    @Composable
    fun Line() {
        val icon = when (step) {
            Step.Failed -> Icons.failed
            Step.Sending -> Icons.play
            Step.Done, Step.Same -> Icons.check
            Step.Skipped -> Icons.close
            else -> Icons.recent
        }
        val hint = why.takeIf { step == Step.Failed } ?: stringResource(word)
        IconRow({ LineIcon(icon) }, name, Modifier, hint, step == Step.Failed)
    }
}

/** Every file that is on its way, at most 200. What did not work comes first. */
@Composable
fun GoingDrawer(
    title: String,
    now: Going,
    onClose: () -> Unit,
    read: suspend () -> List<OneGoing>,
    tryAgain: () -> Unit
) {
    // Many small files are faster than anybody reads.
    val some by produceState<List<OneGoing>?>(null) {
        while (true) {
            value = read()
            delay(500)
        }
    }
    Drawer(title, onClose) { close ->
        if (now.failed > 0) {
            Button(stringResource(R.string.try_again), Modifier.fillMaxWidth().padding(20.dp, 8.dp)) { close(tryAgain) }
        }
        some?.forEach { it.Line() }
    }
}
