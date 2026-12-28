package app.raffdrive.admin

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.files.Again
import app.raffdrive.files.RowBones
import app.raffdrive.net.Answer
import app.raffdrive.raff
import app.raffdrive.ui.OneOf
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.readable
import kotlinx.coroutines.launch

private enum class Part(@StringRes val title: Int) {
    People(R.string.people),
    Groups(R.string.groups),
    Drives(R.string.drives),
    Server(R.string.server)
}

/** Everything about the whole server and everybody on it, with the same four parts as on the website. */
@Composable
fun AdminScreen(showsServer: Boolean, open: (Place) -> Unit, back: () -> Unit) {
    val answers = LocalContext.current.raff.answers
    var part by rememberSaveable { mutableStateOf(if (showsServer) Part.Server else Part.People) }
    // The other parts are there before somebody goes to them.
    LaunchedEffect(Unit) {
        for (one in listOf(answers.groups(), answers.allDrives(""), answers.serverStorage(), answers.sso())) {
            launch { one.load() }
        }
    }
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.admin), back)
        val parts = Part.entries.map { it to stringResource(it.title) }
        OneOf(parts, part, Modifier.readable().padding(16.dp, 12.dp, 16.dp, 4.dp)) { part = it }
        when (part) {
            Part.People -> People()
            Part.Groups -> Groups(open)
            Part.Drives -> Drives(open)
            Part.Server -> ServerPart()
        }
    }
}

/** What is known shows at once, and the server is asked behind it. */
@Composable
fun <T : Any> Loaded(answer: Answer<T>, rows: Int, content: @Composable (T) -> Unit) {
    LaunchedEffect(answer) { answer.load() }
    val now = answer.now
    when {
        now != null -> content(now)
        answer.trouble != null -> Again(answer)
        else -> Skeleton(Modifier.readable()) { Column { repeat(rows) { RowBones(it) } } }
    }
}
