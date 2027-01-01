package app.raffdrive.admin

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.Keep
import app.raffdrive.api.models.NewLimit
import app.raffdrive.api.models.Task
import app.raffdrive.api.models.TaskWithSwitch
import app.raffdrive.api.models.TurnTask
import app.raffdrive.files.Confirm
import app.raffdrive.files.Section
import app.raffdrive.raff
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Dialog
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.MoreRow
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.SpaceBar
import app.raffdrive.ui.SpacePart
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberDoing
import java.text.NumberFormat
import java.time.Instant
import kotlin.math.roundToLong
import kotlinx.coroutines.delay

/** How the server is, and what holds for everybody. */
@Composable
fun ServerPart() {
    val address = LocalContext.current.raff.answers.address()
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().readable()) {
        Part(R.string.address, R.string.address_text)
        Loaded(address, 1) {
            IconRow({ LineIcon(Icons.website) }, it.address)
            it.links?.let { links ->
                val hint = LocalWords.current.line(stringResource(R.string.links), stringResource(R.string.is_fixed))
                IconRow({ LineIcon(Icons.link) }, links, hint = hint)
            }
        }
        SsoPart(address.now?.address.orEmpty())
        MailPart()
        Storage()
        Holds()
        // At the end, because it changes all the time.
        Tasks()
    }
}

/** A title, and a sentence about what stands below it if that does not say it itself. */
@Composable
fun Part(title: Int, text: Int? = null) = Column(Modifier.padding(horizontal = 16.dp)) {
    Section(stringResource(title))
    if (text != null) Text(stringResource(text), Modifier.padding(bottom = 6.dp), Look.colours.mute, style = Look.small)
}

@Composable
private fun Storage() {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    var isAsking by rememberSaveable { mutableStateOf(false) }
    Part(R.string.storage)
    Loaded(raff.answers.serverStorage(), 2) { now ->
        val free = stringResource(R.string.storage_disk_free, words.size(now.diskFree), words.size(now.diskBytes))
        IconRow({ LineIcon(Icons.drive) }, stringResource(R.string.storage_disk), hint = free)
        val name = stringResource(R.string.storage_limit)
        val limit = now.limitBytes?.let { words.size(it) } ?: stringResource(R.string.storage_limit_none)
        val whose = stringResource(R.string.storage_limit_text)
        if (now.isFixed) {
            IconRow({ LineIcon(Icons.limit) }, name, hint = words.line(limit, stringResource(R.string.is_fixed), whose))
        } else {
            MoreRow(Icons.limit, name, words.line(limit, whose), does = stringResource(R.string.change)) {
                isAsking =
                    true
            }
        }
        if (isAsking) LimitDialog(now.limitBytes) { isAsking = false }
    }
    // By itself, because it takes longer.
    Loaded(raff.answers.ownStorage(), 1) { own ->
        val all = own.database + own.words + own.meanings + own.previews
        IconRow({ LineIcon(Icons.database) }, stringResource(R.string.storage_own), hint = words.size(all))
        val parts = listOf(
            SpacePart(stringResource(R.string.storage_database), own.database, Look.colours.accent),
            SpacePart(stringResource(R.string.storage_words), own.words, Look.colours.second),
            SpacePart(stringResource(R.string.task_learning), own.meanings, Look.colours.number),
            SpacePart(stringResource(R.string.storage_previews), own.previews, Look.colours.mute)
        )
        Column(Modifier.padding(start = 72.dp, end = 16.dp, bottom = 8.dp)) { SpaceBar(parts) }
    }
}

@Composable
private fun LimitDialog(now: Long?, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val limit = rememberTextFieldState(inGb(now))
    val doing = rememberDoing()
    Dialog(stringResource(R.string.storage_limit), onClose, stringResource(R.string.save), {
        doing.start(onClose) {
            raff.login.api.put("admin/storage", NewLimit(limit.bytes()))
            raff.answers.serverStorage().load()
        }
    }, isBusy = doing.isBusy, trouble = doing.trouble, isEnabled = limit.isLimit()) {
        LimitField(limit, stringResource(R.string.storage_limit_gb), stringResource(R.string.storage_limit_hint))
    }
}

@Composable
private fun Holds() {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    var ending by remember { mutableStateOf<Keep?>(null) }

    @Composable
    fun nameOf(it: Keep) = if (it.name.isEmpty()) it.drive else stringResource(R.string.hold_of, it.name, it.drive)
    Part(R.string.holds, R.string.holds_text)
    Loaded(raff.answers.holds(), 1) { all ->
        for (one in all) {
            val day = words.day(Instant.parse(one.createdAt).toEpochMilli())
            val since = one.createdBy?.let { stringResource(R.string.when_by, day, it) } ?: day
            val does = stringResource(R.string.hold_remove)
            MoreRow(Icons.hold, nameOf(one), words.line(one.reason, since), does = does) { ending = one }
        }
        if (all.isEmpty()) {
            Text(stringResource(R.string.hold_none), Modifier.padding(16.dp), Look.colours.mute, style = Look.body)
        }
    }
    ending?.let { one ->
        Confirm(
            stringResource(R.string.hold_remove_title, nameOf(one)),
            stringResource(R.string.hold_remove_text),
            stringResource(R.string.hold_remove),
            { ending = null }
        ) {
            raff.login.api.delete<Unit>("admin/keeps/${one.id}")
            raff.answers.holds().load()
        }
    }
}

@Composable
private fun Tasks() {
    val raff = LocalContext.current.raff
    val tasks = raff.answers.tasks()
    var showsFailed by rememberSaveable { mutableStateOf(false) }
    // They go on while somebody looks.
    val here = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(tasks, here) {
        here.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                delay(2000)
                tasks.load()
            }
        }
    }
    Part(R.string.tasks)
    Loaded(tasks, 2) { now ->
        val scanning = now.scanning
        val looking = now.looking
        TaskRow(
            Icons.clean,
            stringResource(R.string.task_scanning),
            scanning,
            stringResource(if (scanning == null) R.string.task_scanning_off else R.string.task_scanning_done)
        )
        TaskRow(
            Icons.reading,
            stringResource(R.string.task_looking),
            looking,
            stringResource(if (looking == null) R.string.task_looking_off else R.string.task_looking_done)
        )
        now.learning?.let { Choice(learningWords, it) }
        now.reading?.let { Choice(readingWords, it) }
        val failed = looking?.failed ?: 0
        if (failed > 0) {
            MoreRow(
                Icons.unreadable,
                pluralStringResource(R.plurals.task_failed, failed.toInt(), failed),
                stringResource(R.string.task_failed_text),
                does = stringResource(R.string.show)
            ) { showsFailed = true }
        }
        if (showsFailed) Failed(failed) { showsFailed = false }
    }
}

@Composable
private fun TaskRow(icon: Int, name: String, task: Task?, over: String) {
    IconRow({ LineIcon(icon) }, name, hint = about(task, over), isTrouble = task?.trouble != null)
    task?.let { Bar(it) }
}

private class ChoiceWords(
    val path: String,
    val icon: Int,
    val name: Int,
    val done: Int,
    val off: Int,
    val start: Int,
    val startText: Int
)

private val learningWords = ChoiceWords(
    "learning",
    Icons.similar,
    R.string.task_learning,
    R.string.task_learning_done,
    R.string.task_learning_off,
    R.string.task_learning_start,
    R.string.task_learning_start_text
)

private val readingWords = ChoiceWords(
    "reading",
    Icons.scan,
    R.string.task_reading,
    R.string.task_reading_done,
    R.string.task_reading_off,
    R.string.task_reading_start,
    R.string.task_reading_start_text
)

/** One that an admin can turn on and off. It asks before something begins that takes long. */
@Composable
private fun Choice(says: ChoiceWords, now: TaskWithSwitch) {
    val raff = LocalContext.current.raff
    val doing = rememberDoing()
    var isAsking by remember { mutableStateOf(false) }
    val (isFixed, isOn, task) = now
    val state = if (isOn) about(task, stringResource(says.done)) else stringResource(says.off)
    val hint = if (isFixed) LocalWords.current.line(state, stringResource(R.string.is_fixed)) else state
    val name = stringResource(says.name)
    suspend fun turn() {
        raff.login.api.put("admin/tasks/${says.path}", TurnTask(!isOn))
        raff.answers.tasks().load()
    }
    val isTrouble = isOn && task.trouble != null
    if (isFixed) {
        IconRow({ LineIcon(says.icon) }, name, hint = hint, isTrouble = isTrouble)
    } else {
        MoreRow(says.icon, name, hint, isOn, isTrouble) {
            if (task.left > 0 && !isOn) isAsking = true else doing.start { turn() }
        }
    }
    if (isAsking) {
        val left = LocalWords.current.count(task.left.toInt())
        Confirm(
            stringResource(says.start),
            stringResource(says.startText, left),
            stringResource(R.string.turn_on),
            { isAsking = false },
            ButtonLook.Main
        ) { turn() }
    }
    Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
    if (isOn) Bar(task)
}

/** How many are left, how fast it is, and when it will be done. */
@Composable
private fun about(task: Task?, over: String): String {
    val left = task?.left ?: 0
    val speed = task?.perMinute
    val words = LocalWords.current
    val parts = mutableListOf<String>()
    if (task == null || left == 0L) {
        parts += over
    } else {
        parts += pluralStringResource(R.plurals.task_left, left.toInt(), left)
        when {
            speed == null -> if (task.trouble == null) parts += stringResource(R.string.task_started)

            else -> {
                parts += if (speed < 1) {
                    stringResource(R.string.task_slow)
                } else {
                    stringResource(R.string.task_speed, NumberFormat.getInstance().format(speed.roundToLong()))
                }
                val rest = words.roughly((task.secondsLeft ?: 0.0).roundToLong())
                parts += stringResource(R.string.upload_left, rest)
            }
        }
    }
    return listOfNotNull(words.line(parts), task?.trouble).joinToString("\n")
}

@Composable
private fun Bar(task: Task) {
    val part = task.part?.toFloat() ?: 0f
    if (part > 0) {
        Mosaic(Modifier.fillMaxWidth().padding(start = 72.dp, end = 16.dp, top = 4.dp, bottom = 8.dp)) { part }
    }
}

/** What no program could read, for example because it is damaged or locked. */
@Composable
private fun Failed(count: Long, onClose: () -> Unit) {
    val raff = LocalContext.current.raff
    val words = LocalWords.current
    val doing = rememberDoing()
    val files = raff.answers.failed()
    Drawer(stringResource(R.string.task_failed_title), onClose, foot = { close ->
        Trouble(doing.trouble, Modifier.padding(16.dp, 8.dp))
        if (!files.now.isNullOrEmpty()) {
            app.raffdrive.ui.Button(
                stringResource(R.string.try_again),
                Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp),
                ButtonLook.Main,
                doing.isBusy
            ) {
                doing.start({ close {} }) {
                    raff.login.api.post<Unit, Unit>("admin/tasks/failed", Unit)
                    raff.answers.tasks().load()
                }
            }
        }
    }) {
        Loaded(files, 4) { all ->
            for (one in all) {
                IconRow(
                    {
                        LineIcon(Icons.unreadable)
                    },
                    one.name,
                    hint = words.line(
                        one.drive,
                        words.size(one.bytes),
                        if (one.places > 1) stringResource(R.string.task_failed_places, one.places) else null,
                        one.why
                    )
                )
            }
            val says = when {
                all.isEmpty() -> stringResource(R.string.task_failed_none)
                count > all.size -> stringResource(R.string.task_failed_more, all.size.toLong(), count)
                else -> null
            }
            if (says != null) Text(says, Modifier.padding(16.dp), Look.colours.mute, style = Look.body)
        }
    }
}
