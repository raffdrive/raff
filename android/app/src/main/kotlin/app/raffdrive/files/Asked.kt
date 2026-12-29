package app.raffdrive.files

import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.Icons
import app.raffdrive.ui.NameDialog
import kotlinx.coroutines.launch

enum class Question { Menu, Share, Rename, Move, Copy, Tags, Versions, Details }

/** Something about one file or several that is open over everything else. */
class Asked(
    val items: List<Entry>,
    val question: Question = Question.Menu,
    /** Something was done with them. */
    val onDone: () -> Unit = {}
) {
    fun then(question: Question) = Asked(items, question, onDone)
}

/** What somebody asked about a file, wherever they see it. `onGone` hears of what is not there any more. */
@Composable
fun Asked(asked: Asked, ask: (Asked?) -> Unit, onGone: (List<Entry>) -> Unit) {
    val raff = LocalContext.current.raff
    val actions = raff.actions
    val close = { ask(null) }
    // One of them can change while this is open, for example its star.
    val live by remember(asked) { raff.files.live(asked.items.map(::lineOf)) }.collectAsStateWithLifecycle(null)
    val items = live?.map { it.item } ?: asked.items
    val item = items.firstOrNull() ?: return close()
    when (asked.question) {
        Question.Menu -> Menu(items, { ask(asked.then(it)) }, close) { gone ->
            asked.onDone()
            onGone(gone)
        }

        Question.Share -> Share(item.id, item.name, isDrive = false, close)

        Question.Versions -> Versions(item, close)

        Question.Tags -> Tags(items) {
            close()
            asked.onDone()
        }

        Question.Details -> Details(item, close) { ask(asked.then(it)) }

        Question.Rename -> NameDialog(
            stringResource(R.string.rename_title, item.name),
            stringResource(R.string.rename),
            item.name,
            close
        ) {
            actions.rename(item, it)
            asked.onDone()
        }

        Question.Move -> Move(items, close) { folder, name ->
            close()
            actions.move(items, folder, name)
            asked.onDone()
        }

        Question.Copy -> Copy(items, close) { folder, name ->
            close()
            actions.copy(items, folder, name)
            asked.onDone()
        }
    }
}

private fun lineOf(item: Entry) = app.raffdrive.store.Line(item)

/** Everything that can be done with one file or with several. The same as `entries.ts` on the website. */
@Composable
private fun Menu(
    items: List<Entry>,
    ask: (Question) -> Unit,
    onClose: () -> Unit,
    onDone: (gone: List<Entry>) -> Unit
) {
    val raff = LocalContext.current.raff
    val actions = raff.actions
    val one = items.singleOrNull()
    val mayShare = one != null && may(one.level, Level.manage)
    // Whoever opens this often wants to share next. Then it is there already.
    LaunchedEffect(Unit) {
        if (mayShare) launch { raff.answers.access(one.id).load() }
        if (mayShare) launch { raff.answers.link(one.id).load() }
    }
    val isStarred = items.all { it.isStarred }
    val mayEdit = items.all { may(it.level, Level.edit) }
    val isSafe = items.none { it.scan == Scan.infected }
    val stays by raff.kept.now.collectAsStateWithLifecycle()
    val title = one?.name ?: pluralStringResource(R.plurals.selected, items.size, items.size)
    Drawer(title, onClose, one?.let { { Picture(it, Modifier.size(42.dp)) } }) { close ->
        if (mayShare) {
            DrawerItem(Icons.shared, stringResource(R.string.share)) { close { ask(Question.Share) } }
            if (one.hasLink) {
                DrawerItem(Icons.link, stringResource(R.string.copy_link)) {
                    close { actions.copyLink(one) }
                }
            }
        }
        if (items.none { it.isFolder } && isSafe) {
            DrawerItem(Icons.send, stringResource(R.string.send_copy)) { close { raff.handing.send(items) } }
        }
        // Somebody who only got this file has no folder for what is in it.
        if (one != null && one.isZip && isSafe && mayEdit && one.folder != null) {
            DrawerItem(Icons.unpack, stringResource(R.string.unpack)) { close { actions.unpack(one) } }
        }
        if (one != null && !one.isFolder && isSafe) {
            DrawerItem(Icons.openWith, stringResource(R.string.open_with)) { close { raff.handing.open(one) } }
        }
        if (isSafe) {
            DrawerItem(Icons.download, stringResource(R.string.download)) {
                close {
                    actions.save(items)
                    onDone(emptyList())
                }
            }
            val isKept = items.all { it.id in stays.chosen }
            // Something in a folder that stays also stays, until the folder does not.
            val byFolder = !isKept && items.all { it.id in stays.here }
            if (!byFolder) {
                val keep = stringResource(if (isKept) R.string.keep_not else R.string.keep)
                DrawerItem(if (isKept) Icons.keptNot else Icons.kept, keep) {
                    close {
                        raff.life.launch { if (isKept) raff.kept.leave(items) else raff.kept.keep(items) }
                        onDone(emptyList())
                    }
                }
            }
        }
        if (one != null && mayEdit) {
            DrawerItem(Icons.rename, stringResource(R.string.rename)) { close { ask(Question.Rename) } }
        }
        if (mayEdit) DrawerItem(Icons.move, stringResource(R.string.move)) { close { ask(Question.Move) } }
        DrawerItem(Icons.copy, stringResource(R.string.copy)) { close { ask(Question.Copy) } }
        val star = stringResource(if (isStarred) R.string.unstar else R.string.star)
        DrawerItem(if (isStarred) Icons.unstar else Icons.star, star) {
            close {
                actions.star(items, !isStarred)
                onDone(emptyList())
            }
        }
        DrawerItem(Icons.tag, stringResource(R.string.tags)) { close { ask(Question.Tags) } }
        if (one != null && !one.isFolder) {
            DrawerItem(Icons.versions, stringResource(R.string.versions)) { close { ask(Question.Versions) } }
        }
        if (one != null && one.hasWords) {
            val search = LocalContext.current.raff.search
            val name = stringResource(R.string.similar_to, one.name)
            DrawerItem(Icons.similar, stringResource(R.string.similar_files)) {
                close {
                    search.names[Wanted.LIKE to one.id] = name
                    actions.toOpen.value = Place.Search(Wanted(filters = mapOf(Wanted.LIKE to one.id)))
                }
            }
        }
        if (one != null) {
            DrawerItem(Icons.aroundDays, stringResource(R.string.days_around)) {
                close { actions.toOpen.value = Place.Search(Wanted.around(one.changedAt)) }
            }
        }
        if (one != null) DrawerItem(Icons.about, stringResource(R.string.details)) { close { ask(Question.Details) } }
        if (mayEdit) {
            DrawerItem(Icons.bin, stringResource(R.string.remove_file), isDanger = true) {
                close {
                    actions.remove(items)
                    onDone(items)
                }
            }
        }
    }
}

@Composable
private fun Move(items: List<Entry>, onClose: () -> Unit, onChosen: (String, String) -> Unit) = ChooseFrom(
    items,
    pluralStringResource(R.plurals.move_title, items.size, items.size, items.first().name),
    stringResource(R.string.move_here),
    items.first().folder,
    onClose,
    onChosen
)

/** A copy can also stand next to what it was made from. */
@Composable
private fun Copy(items: List<Entry>, onClose: () -> Unit, onChosen: (String, String) -> Unit) = ChooseFrom(
    items,
    pluralStringResource(R.plurals.copy_title, items.size, items.size, items.first().name),
    stringResource(R.string.copy_here),
    null,
    onClose,
    onChosen
)

/** It begins where they are. */
@Composable
private fun ChooseFrom(
    items: List<Entry>,
    title: String,
    yes: String,
    from: String?,
    onClose: () -> Unit,
    onChosen: (String, String) -> Unit
) {
    val files = LocalContext.current.raff.files
    val myFiles = stringResource(R.string.my_files)
    // Reading the way takes a few milliseconds.
    val way by produceState<List<Pair<String, String>>?>(null) {
        value = files.wayTo(items.first().folder).map { (id, name) -> id to name.ifEmpty { myFiles } }
    }
    ChooseFolder(
        title,
        yes,
        onClose,
        items.map { it.id }.toSet(),
        way ?: return,
        from,
        onChosen
    )
}
