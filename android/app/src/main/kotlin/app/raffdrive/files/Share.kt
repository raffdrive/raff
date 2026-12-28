package app.raffdrive.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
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
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Access
import app.raffdrive.api.models.Give
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Somebody
import app.raffdrive.login.LocalAccount
import app.raffdrive.net.Answer
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Field
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.WordButton
import app.raffdrive.ui.cover
import app.raffdrive.ui.explain
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberDoing
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/** Neither a person nor a group may open it, but whoever has the public link. */
val Access.isLink get() = person == null && group == null

val levels = mapOf(
    Level.view to R.string.level_view,
    Level.edit to R.string.level_edit,
    Level.manage to R.string.level_manage
)

/** Who may open it. Over everything else, because somebody types here. A whole drive has no public link. */
@Composable
fun Share(id: String, name: String, isDrive: Boolean, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val access = remember(id) { raff.answers.access(id) }
    LaunchedEffect(access) { access.load() }
    val doing = rememberDoing()

    /** Shows it at once, and then the server hears of it. */
    fun change(now: (List<Access>) -> List<Access>, send: suspend () -> Unit) {
        access.now = access.now?.let(now)
        doing.start {
            try {
                send()
            } finally {
                raff.life.launch {
                    access.load()
                    quietly { raff.files.askNow() }
                }
            }
        }
    }
    val api = raff.login.api
    val path = "items/$id/access"
    suspend fun give(it: Give) = api.ask<Unit>("PUT", path, api.say(it))

    BackHandler(onBack = onClose)
    Column(Modifier.fillMaxSize().background(Look.colours.paper).cover()) {
        // Everything about a drive is a place of its own. For a file it lies on top of the list.
        if (isDrive) {
            TopBar(name, onClose)
        } else {
            TopBar(
                stringResource(R.string.share_title, name),
                onClose,
                back = Icons.close to stringResource(R.string.close)
            )
        }
        Column(
            Modifier.weight(1f).imePadding().verticalScroll(rememberScrollState()).navigationBarsPadding().readable()
                .padding(top = 16.dp, bottom = 24.dp)
        ) {
            Find(access.now.orEmpty()) { who, level ->
                val new = Access(
                    group = who.id.takeIf { who.isGroup },
                    id = who.id,
                    isHere = true,
                    level = level,
                    name = who.name,
                    person = who.id.takeIf { !who.isGroup }
                )
                change({ it + new }) { give(Give(level, new.group, new.person)) }
            }
            Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
            Section(stringResource(R.string.seen_by), Modifier.padding(horizontal = 16.dp))
            Seen(access, { line, level ->
                change({ all -> all.map { if (it.id == line.id) line.copy(level = level) else it } }) {
                    give(Give(level, line.group, line.person))
                }
            }) { line -> change({ it - line }) { api.delete<Unit>("$path/${line.id}") } }
            if (!isDrive) PublicLink(id, access.trouble != null)
        }
    }
}

/** Who gets access, and what they can do then. */
@Composable
private fun Find(known: List<Access>, onPick: (Somebody, Level) -> Unit) {
    var level by rememberSaveable { mutableStateOf(Level.view) }
    FindSomebody(
        stringResource(R.string.share_with),
        rememberTextFieldState(),
        { one -> known.none { it.person == one.id || it.group == one.id } },
        { onPick(it, level) }
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            val title = stringResource(R.string.share_level)
            Text(title, Modifier.weight(1f, fill = false), Look.colours.mute, style = Look.body)
            LevelButton(level, title, onChange = { level = it })
        }
    }
}

/** Finds people and groups by a part of their name or address. */
@Composable
fun FindSomebody(
    name: String,
    typed: TextFieldState,
    isNew: (Somebody) -> Boolean,
    onPick: (Somebody) -> Unit,
    below: @Composable () -> Unit = {}
) {
    val raff = LocalContext.current.raff
    var found by remember { mutableStateOf<List<Somebody>?>(null) }
    LaunchedEffect(Unit) {
        snapshotFlow { typed.text.trim().toString() }.collectLatest { text ->
            if (text.isEmpty()) {
                found = null
            } else {
                delay(150)
                quietly { found = raff.login.api.ask("GET", "somebody", null, "text" to text) }
            }
        }
    }
    Column(Modifier.padding(horizontal = 16.dp)) {
        Field(name, typed, example = stringResource(R.string.share_search))
        below()
    }
    val new = found?.filter(isNew) ?: return
    Column(Modifier.padding(vertical = 4.dp).background(Look.colours.panel)) {
        for (one in new.take(6)) FoundRow(one) { pick(typed, one, onPick) }
        if (new.isEmpty()) {
            Text(
                stringResource(R.string.share_nobody),
                Modifier.fillMaxWidth().padding(16.dp),
                Look.colours.mute,
                style = Look.body
            )
        }
    }
}

private fun pick(typed: TextFieldState, one: Somebody, onPick: (Somebody) -> Unit) {
    onPick(one)
    typed.clearText()
}

@Composable
private fun FoundRow(one: Somebody, onPick: () -> Unit) {
    val hint = one.email ?: stringResource(R.string.group)
    val icon = if (one.isGroup) Icons.shared else Icons.person
    IconRow({ LineIcon(icon) }, one.name, Modifier.clickable(onClick = onPick), hint) {
        Text(
            stringResource(R.string.add_menu),
            Modifier.padding(end = 12.dp),
            Look.colours.accent,
            style = Look.strong
        )
    }
}

@Composable
private fun Seen(access: Answer<List<Access>>, onChange: (Access, Level) -> Unit, onTake: (Access) -> Unit) {
    val lines = access.now
    if (lines == null) {
        return if (access.trouble == null) Skeleton { RowBones(0) } else Again(access)
    }
    val me = LocalAccount.current.id
    for (line in lines) {
        val name = when {
            line.isLink -> stringResource(R.string.anyone_with_link)
            line.person == me -> stringResource(R.string.name_you, line.name)
            else -> line.name
        }
        val icon = when {
            line.isLink -> Icons.link
            line.group != null -> Icons.shared
            else -> Icons.person
        }
        val isAbove = !line.isHere && line.level != Level.owner
        val hint = if (isAbove) stringResource(R.string.share_above) else null
        IconRow({ LineIcon(icon) }, name, hint = hint) {
            if (line.isLink || !line.isHere || line.level == Level.owner) {
                Text(
                    stringResource(levels[line.level] ?: R.string.level_owner),
                    Modifier.padding(horizontal = 12.dp),
                    Look.colours.mute,
                    style = Look.body
                )
            } else {
                LevelButton(line.level, stringResource(R.string.level_of, line.name), line.name, {
                    onChange(line, it)
                }) { onTake(line) }
            }
        }
    }
}

/** What somebody may do. With `onTake`, it can also be taken away from them. */
@Composable
private fun LevelButton(
    level: Level,
    title: String,
    name: String = "",
    onChange: (Level) -> Unit,
    onTake: (() -> Unit)? = null
) {
    var isOpen by remember { mutableStateOf(false) }
    WordButton(stringResource(levels.getValue(level)), title) { isOpen = true }
    if (!isOpen) return
    val icons = mapOf(Level.view to Icons.look, Level.edit to Icons.rename, Level.manage to Icons.shared)
    Drawer(title, { isOpen = false }) { close ->
        for ((one, text) in levels) {
            DrawerItem(icons.getValue(one), stringResource(text), isChosen = one == level) { close { onChange(one) } }
        }
        if (onTake != null) {
            DrawerItem(Icons.close, stringResource(R.string.take_access, name), isDanger = true) { close(onTake) }
        }
    }
}

/** The way out for something that could not be loaded. */
@Composable
fun <T : Any> Again(answer: Answer<T>) {
    val scope = rememberCoroutineScope()
    val trouble = answer.trouble ?: return
    Column(Modifier.padding(16.dp, 8.dp)) {
        Trouble(LocalResources.current.explain(trouble))
        Button(stringResource(R.string.try_again), look = ButtonLook.Plain) { scope.launch { answer.load() } }
    }
}
