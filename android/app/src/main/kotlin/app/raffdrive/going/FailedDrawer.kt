package app.raffdrive.going

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.ui.Button
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Icons

/** Which ones did not work, and why. */
@Composable
fun FailedDrawer(title: String, failed: List<Pair<String, String?>>, onClose: () -> Unit, tryAgain: () -> Unit) =
    Drawer(title, onClose) { close ->
        Button(stringResource(R.string.try_again), Modifier.fillMaxWidth().padding(20.dp, 8.dp)) { close(tryAgain) }
        for ((name, why) in failed) DrawerItem(Icons.failed, name, why) {}
    }
