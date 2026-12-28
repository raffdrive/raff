package app.raffdrive.files

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.triStateToggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TriStateCheckbox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Button
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Field
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.NameDialog
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.asWritten
import app.raffdrive.ui.breathing
import app.raffdrive.ui.cover
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberDoing
import kotlinx.coroutines.launch

/** The tags of these files, over everything else, because somebody types here. Every press counts at once. */
@Composable
fun Tags(items: List<Entry>, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val all by raff.files.tags.collectAsStateWithLifecycle()
    val trouble = ask("tags") { raff.files.loadTags() }
    val text = rememberTextFieldState()
    val typed = text.text.toString().trim()
    val same = all?.find { it.name.equals(typed, true) }
    val isNew = typed.isNotEmpty() && all != null && same == null
    val doing = rememberDoing()

    fun add() {
        if (typed.isEmpty() || all == null) return
        doing.start {
            raff.actions.tag(items, same?.id ?: raff.files.addTag(typed), true)
            text.clearText()
        }
    }
    BackHandler(onBack = onClose)
    Column(Modifier.fillMaxSize().background(Look.colours.paper).cover()) {
        TopBar(
            pluralStringResource(R.plurals.tags_title, items.size, items.size, items.first().name),
            onClose,
            back = Icons.close to stringResource(R.string.close)
        )
        Column(
            Modifier.weight(1f).imePadding().verticalScroll(rememberScrollState()).navigationBarsPadding().readable()
                .padding(vertical = 16.dp)
        ) {
            Field(
                stringResource(R.string.tag_find),
                text,
                Modifier.padding(horizontal = 16.dp),
                keyboard = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                onDone = ::add
            )
            Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
            val tags = all
            if (tags == null) return@Column NoTagsYet(trouble, 3)
            if (isNew) {
                val press = Modifier.clickable(role = Role.Button, onClick = ::add).breathing(doing.isBusy)
                TagLine(press) {
                    Icon(painterResource(Icons.add), null, Modifier.size(22.dp), Look.colours.accent)
                    Text(stringResource(R.string.tag_add, typed), color = Look.colours.accent, style = Look.strong)
                }
            }
            for (tag in tags.filter { typed.lowercase() in it.name.lowercase() }) {
                val state = when (items.count { tag.id in it.tagIds }) {
                    0 -> ToggleableState.Off
                    items.size -> ToggleableState.On
                    else -> ToggleableState.Indeterminate
                }
                TagLine(
                    Modifier.triStateToggleable(state, role = Role.Checkbox) {
                        raff.actions.tag(items, tag.id, state != ToggleableState.On)
                    }
                ) {
                    TriStateCheckbox(state, null, Modifier.size(22.dp))
                    Text(tag.name, color = Look.colours.ink, style = Look.name.asWritten())
                }
            }
            if (tags.isEmpty() && typed.isEmpty()) {
                Text(
                    stringResource(R.string.tags_text),
                    Modifier.padding(16.dp),
                    Look.colours.mute,
                    style = Look.body
                )
            }
        }
    }
}

/** They are on their way, or something is wrong. */
@Composable
private fun NoTagsYet(trouble: String?, rows: Int) {
    val files = LocalContext.current.raff.files
    val scope = rememberCoroutineScope()
    if (trouble == null) return Skeleton { Column { repeat(rows) { RowBones(it) } } }
    Nothing(trouble, null, isTrouble = true) {
        Button(stringResource(R.string.try_again)) { scope.launch { quietly { files.loadTags() } } }
    }
}

@Composable
private fun TagLine(modifier: Modifier, content: @Composable RowScope.() -> Unit) = Row(
    modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 20.dp, vertical = 6.dp),
    Arrangement.spacedBy(18.dp),
    Alignment.CenterVertically,
    content
)

/** All the words that somebody gave to files and folders. */
@Composable
fun TagsScreen(open: (Place) -> Unit, back: () -> Unit) {
    val files = LocalContext.current.raff.files
    val tags by files.tags.collectAsStateWithLifecycle()
    val trouble = ask("tags") { files.loadTags() }
    Column(Modifier.fillMaxSize()) {
        TopBar(stringResource(R.string.tags), back)
        val all = tags ?: return@Column NoTagsYet(trouble, 6)
        if (all.isEmpty()) {
            return@Column Nothing(stringResource(R.string.empty_tags), stringResource(R.string.empty_tags_text))
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
            items(all, { it.id }) { tag ->
                Box(Modifier.animateItem().readable()) {
                    MoreRow(Icons.tag, tag.name) { open(Place.Tag(tag.id, tag.name)) }
                }
            }
        }
    }
}

/** Everything with one tag, wherever it is. */
@Composable
fun TagScreen(id: String, name: String, open: (Place) -> Unit, back: () -> Unit) {
    val files = LocalContext.current.raff.files
    val list = withTag(id)
    val (listing, choices) = follow(list, true) { files.folder(list) }
    val trouble = ask(list) { files.load(list) }
    val picked = remember { Picked() }
    val tags by files.tags.collectAsStateWithLifecycle()
    val title = tags?.find { it.id == id }?.name ?: name
    var asked by rememberSaveable { mutableStateOf<TagQuestion?>(null) }
    val close = { asked = null }
    Column(Modifier.fillMaxSize()) {
        PickBar(picked, listing?.lines.orEmpty(), null) {
            TopBar(title, back, {
                IconButton(Icons.more, stringResource(R.string.more, title), tint = Look.colours.barInk) {
                    asked = TagQuestion.Menu
                }
            })
        }
        FileList(
            listing,
            choices,
            doing(listing?.lines.orEmpty(), picked, open),
            { quietly { files.load(list) } },
            { Nothing(stringResource(R.string.empty_tag), stringResource(R.string.empty_tags_text)) },
            trouble = trouble
        )
    }
    when (asked) {
        TagQuestion.Menu -> Drawer(title, close) { slide ->
            DrawerItem(Icons.rename, stringResource(R.string.rename)) { slide { asked = TagQuestion.Rename } }
            DrawerItem(Icons.bin, stringResource(R.string.tag_remove), isDanger = true) {
                slide { asked = TagQuestion.Remove }
            }
        }

        TagQuestion.Rename -> NameDialog(
            stringResource(R.string.rename_title, title),
            stringResource(R.string.rename),
            title,
            close
        ) { files.renameTag(id, it) }

        TagQuestion.Remove -> Confirm(
            stringResource(R.string.tag_remove_title, title),
            stringResource(R.string.tag_remove_text),
            stringResource(R.string.tag_remove),
            close
        ) {
            files.removeTag(id)
            back()
        }

        null -> {}
    }
}

private enum class TagQuestion { Menu, Rename, Remove }

/** The names of the tags of a file, in their order. */
@Composable
fun tagsOf(item: Entry): List<String> {
    if (item.tags.isEmpty()) return emptyList()
    val all by LocalContext.current.raff.files.tags.collectAsStateWithLifecycle()
    return remember(all, item.tags) { all.orEmpty().filter { it.id in item.tagIds }.map { it.name } }
}
