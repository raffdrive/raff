package app.raffdrive.admin

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.GroupName
import app.raffdrive.api.models.Member
import app.raffdrive.api.models.NewGroup
import app.raffdrive.files.Again
import app.raffdrive.files.Confirm
import app.raffdrive.files.FindSomebody
import app.raffdrive.files.RowBones
import app.raffdrive.raff
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.NameDialog
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.YellowButton
import app.raffdrive.ui.belowAdd
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberDoing
import app.raffdrive.ui.rememberListAtTop

@Composable
fun Groups(open: (Place) -> Unit) {
    val raff = LocalContext.current.raff
    var isNaming by rememberSaveable { mutableStateOf(false) }
    var made by remember { mutableStateOf<Place?>(null) }
    val add = stringResource(R.string.group_add)
    Box(Modifier.fillMaxSize()) {
        Column { AllGroups(open) }
        YellowButton(add, Modifier.align(Alignment.BottomEnd).navigationBarsPadding()) { isNaming = true }
    }
    if (isNaming) {
        NameDialog(add, stringResource(R.string.add), "", {
            isNaming = false
            made?.let(open)
            made = null
        }) { name ->
            val new: NewGroup = raff.login.api.post("admin/groups", GroupName(name))
            raff.answers.groups().load()
            made = Place.Group(new.id, name)
        }
    }
}

@Composable
private fun AllGroups(open: (Place) -> Unit) {
    val text = stringResource(R.string.groups_text)
    Text(text, Modifier.readable().padding(16.dp, 8.dp), Look.colours.mute, style = Look.body)
    Loaded(LocalContext.current.raff.answers.groups(), 3) { groups ->
        LazyColumn(Modifier.fillMaxSize(), rememberListAtTop(groups), belowAdd()) {
            items(groups, { it.id }) { one ->
                Box(Modifier.animateItem().readable()) {
                    val people = pluralStringResource(R.plurals.group_people, one.people.toInt(), one.people)
                    MoreRow(Icons.shared, one.name, people, does = stringResource(R.string.change)) {
                        open(Place.Group(one.id, one.name))
                    }
                }
            }
            if (groups.isEmpty()) {
                item {
                    val none = stringResource(R.string.group_none)
                    Text(none, Modifier.readable().padding(16.dp), Look.colours.mute, style = Look.body)
                }
            }
        }
    }
}

private enum class GroupWish { Menu, Rename, Remove }

/** Who is in a group. */
@Composable
fun GroupScreen(id: String, first: String, back: () -> Unit) {
    val raff = LocalContext.current.raff
    val answers = raff.answers
    val name = answers.groups().now?.find { it.id == id }?.name ?: first
    val members = remember(id) { answers.members(id) }
    LaunchedEffect(members) { members.load() }
    val typed = rememberTextFieldState()
    val doing = rememberDoing()
    var wish by rememberSaveable { mutableStateOf<GroupWish?>(null) }
    var isGone by remember { mutableStateOf(false) }
    var waiting by remember { mutableIntStateOf(0) }
    val path = "admin/groups/$id"

    /** Shows it at once, and then the server hears of it. After the last one it says how it is now. */
    fun change(now: (List<Member>) -> List<Member>, send: suspend () -> Unit) {
        members.now = members.now?.let(now)
        waiting++
        doing.start {
            try {
                send()
            } finally {
                if (--waiting == 0) {
                    members.load()
                    answers.groups().load()
                }
            }
        }
    }
    Column(Modifier.fillMaxSize().imePadding()) {
        TopBar(name, back, {
            IconButton(Icons.more, stringResource(R.string.more, name), tint = Look.colours.barInk) {
                wish = GroupWish.Menu
            }
        })
        Column(Modifier.readable().padding(top = 16.dp)) {
            val known = members.now.orEmpty().map { it.id }
            FindSomebody(stringResource(R.string.group_members), typed, { !it.isGroup && it.id !in known }, { one ->
                change({ it + Member(one.email.orEmpty(), one.id, one.name) }) {
                    raff.login.api.ask<Unit>("PUT", "$path/people/${one.id}")
                }
            })
            Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
        }
        val all = members.now ?: return@Column if (members.trouble != null) {
            Again(members)
        } else {
            Skeleton(Modifier.readable()) { Column { repeat(3) { RowBones(it) } } }
        }
        // The field finds who is new, and here whoever is in it already.
        val text = typed.text.trim().toString()
        val shown = remember(all, text) { all.filter { text.lowercase() in "${it.name} ${it.email}".lowercase() } }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
            items(shown, { it.id }) { one ->
                IconRow({ LineIcon(Icons.person) }, one.name, Modifier.animateItem().readable(), one.email) {
                    IconButton(Icons.close, stringResource(R.string.take_access, one.name)) {
                        change({ it - one }) { raff.login.api.delete<Unit>("$path/people/${one.id}") }
                    }
                }
            }
            if (all.isEmpty()) {
                item {
                    val none = stringResource(R.string.group_empty)
                    Text(none, Modifier.readable().padding(16.dp), Look.colours.mute, style = Look.body)
                }
            }
        }
    }
    when (wish) {
        GroupWish.Menu -> Drawer(name, { wish = null }) { close ->
            DrawerItem(Icons.rename, stringResource(R.string.group_rename)) { close { wish = GroupWish.Rename } }
            DrawerItem(Icons.bin, stringResource(R.string.group_remove), isDanger = true) {
                close { wish = GroupWish.Remove }
            }
        }

        GroupWish.Rename -> NameDialog(
            stringResource(R.string.group_rename),
            stringResource(R.string.save),
            name,
            { wish = null }
        ) {
            raff.login.api.put(path, GroupName(it))
            answers.groups().load()
        }

        GroupWish.Remove -> Confirm(
            stringResource(R.string.remove_title, name),
            stringResource(R.string.group_remove_text),
            stringResource(R.string.group_remove),
            {
                wish = null
                if (isGone) back()
            }
        ) {
            raff.login.api.delete<Unit>(path)
            answers.groups().load()
            isGone = true
        }

        null -> {}
    }
}
