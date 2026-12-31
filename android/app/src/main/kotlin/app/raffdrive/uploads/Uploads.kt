package app.raffdrive.uploads

import android.net.Uri
import androidx.core.net.toUri
import app.raffdrive.api.models.IfExists
import app.raffdrive.api.models.Outcome
import app.raffdrive.going.Going
import app.raffdrive.going.Meter
import app.raffdrive.going.OneGoing
import app.raffdrive.going.Runner
import app.raffdrive.login.NotLoggedIn
import app.raffdrive.net.Api
import app.raffdrive.net.LoggedOut
import app.raffdrive.net.Refused
import app.raffdrive.store.Batch
import app.raffdrive.store.Entries
import app.raffdrive.store.Setting
import app.raffdrive.store.Step
import app.raffdrive.store.StepCount
import app.raffdrive.store.Store
import app.raffdrive.store.Upload
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Everything that is on its way to the server. What waits stands in the store, so it goes on where
 * it stopped after a lost network, a closed app or a restart of the phone.
 */
class Uploads(
    private val batch: Batch,
    store: Store,
    private val source: Source,
    private val life: CoroutineScope,
    private val api: suspend () -> Api,
    private val words: (Throwable) -> String,
    /** Something new is there, or the phone is not logged in any more. */
    private val onNews: suspend () -> Unit,
    private val onLoggedOut: suspend () -> Unit,
    /** The phone keeps the app awake as long as there is something to do. */
    private val stayAwake: (hasNewRules: Boolean) -> Unit,
    private val piece: Long = PIECE,
    /** The folder is gone, or this person may not add to it any more. */
    private val onNoFolder: suspend (String) -> Unit = {}
) {
    private val waiting = store.waiting()
    private val photos = store.photos()
    private val settings = store.settings()
    private val paused = "paused ${batch.name}"

    private val going = MutableStateFlow(Going())
    val now: StateFlow<Going> = going.asStateFlow()

    /** How much of what is on its way left already, above what is there for sure. */
    private val onItsWay = ConcurrentHashMap<Long, Long>()
    private val sent = AtomicLong()

    private val turn = Mutex()
    private val runner = Runner(life, { going.update { it.copy(isFull = true) } }, ::run)

    /** They still look through what somebody chose. */
    private val readers = ConcurrentHashMap.newKeySet<Job>()
    private val news = MutableStateFlow(0)
    private var busy = 0
    private var isComparing = false

    /** How full a bundle is, at most. Finds the right size for this connection by itself. */
    private var fill = 0.1
    private val hurry = Channel<Unit>(Channel.CONFLATED)

    /** Somebody is logged in: what waits from the last time goes on. */
    suspend fun wakeUp() {
        going.update { it.copy(isPaused = settings.get(paused) != null) }
        count()
        startIfNeeded()
        // The app was closed while it still looked through a folder.
        if (readers.isEmpty()) {
            for (it in waiting.some(batch, Step.Reading, Int.MAX_VALUE)) {
                life.launch {
                    walkAgain(it)
                }
            }
        }
    }

    private fun startIfNeeded() {
        if (now.value.let { it.isShown && !it.isOver }) start()
    }

    /** With other rules for when it may go. */
    suspend fun beginAgain() {
        runner.stop()
        if (now.value.let { it.isShown && !it.isOver }) stayAwake(true)
    }

    /** Uploads these files into this folder, but nothing that is there already. */
    suspend fun add(folder: String, uris: List<Uri>, isBorrowed: Boolean = false) = reading(folder) {
        // One that cannot be read is shown as such, instead of missing without a word.
        val picked = uris.map { source.look(it) ?: Picked(it, it.lastPathSegment ?: "?", false, null, null) }.map {
            it to
                (isBorrowed || !source.keep(it.uri))
        }
        // Two files from different places can have the same name. Whoever picked both wants both.
        val twins = picked.groupingBy { (it, _) -> it.path }.eachCount().filterValues { it > 1 }.keys
        fun toUpload(it: Picked) =
            upload(folder, it, if (it.path in twins) IfExists.keepBoth else IfExists.newVersion)
        val (copied, kept) = picked.partition { (it, isCopied) -> isCopied || (it.bytes ?: 0) == 0L }
        if (kept.isNotEmpty()) put(kept.map { (it, _) -> toUpload(it) })
        for (some in copied.chunked(20)) put(some.map { (it, _) -> toUpload(source.copy(it)) })
    }

    /** A whole folder, with everything in it. */
    suspend fun addTree(folder: String, tree: Uri) = reading(folder) {
        source.keep(tree)
        // As long as this one waits, not everything in the folder was found.
        val itself = upload(folder, Picked(tree, "", true, null, null)).copy(step = Step.Reading)
        walk(itself.copy(id = waiting.add(itself)))
    }

    private suspend fun walk(tree: Upload) {
        val uri = tree.uri.toUri()
        val name = source.nameOf(uri)
        val closed = ArrayList<String>()
        if (name != null) {
            source.walk(uri, name, closed::add).map(source::withSize).chunked(200)
                .forEach { some -> put(some.map { upload(tree.folder, it) }) }
        }
        if (name != null && closed.isEmpty()) {
            waiting.forget(listOf(tree))
        } else {
            val path = closed.firstOrNull() ?: uri.lastPathSegment ?: "?"
            waiting.closed(tree.id, path, words(Unreadable(tree.id)))
        }
    }

    /** What arrived already is found again, and the server says that it is the same. */
    private suspend fun walkAgain(tree: Upload) = reading(tree.folder) {
        waiting.set(listOf(tree.id), Step.Reading)
        waiting.forgetBelow(tree.uri, tree.id)
        walk(tree)
    }

    /** What another app wrote is the new version of the file with this name. Nobody is asked. */
    suspend fun addOwn(folder: String, file: File) = reading(folder) {
        val size = file.length()
        val it = Upload(0, batch, "${file.toUri()}", folder, file.name, false, size, file.lastModified())
        val old = turn.withLock { waiting.replaceOlder(it.copy(step = Step.Ready, isOwn = true)) }
        source.forget(waiting.needed(), old)
        put(emptyList())
    }

    private fun upload(folder: String, it: Picked, ifExists: IfExists = IfExists.newVersion) = Upload(
        batch = batch,
        uri = "${it.uri}",
        folder = folder,
        path = it.path,
        isFolder = it.isFolder,
        bytes = it.bytes ?: 0,
        changedAt = it.changedAt,
        ifExists = ifExists,
        step = if (it.hasNoSize) Step.Failed else Step.New,
        why = if (it.hasNoSize) words(Unreadable(0)) else null
    )

    private suspend fun reading(folder: String, read: suspend () -> Unit) {
        clear()
        going.update { it.copy(reading = it.reading ?: 0, to = it.to + folder) }
        val reader = life.launch { read() }.also(readers::add)
        try {
            reader.join()
        } finally {
            readers -= reader
            if (readers.isEmpty()) going.update { it.copy(reading = null) }
            count()
        }
    }

    private suspend fun put(some: List<Upload>) {
        waiting.add(some)
        going.update { it.copy(reading = it.reading?.plus(some.count { one -> !one.isFolder })) }
        count()
        start()
        news.value += 1
    }

    /** What happens with those whose name is taken. */
    suspend fun answer(ifExists: IfExists) {
        val isLeftOut = ifExists == IfExists.skip
        if (isLeftOut) waiting.move(batch, Step.Asked, Step.Skipped) else waiting.answer(batch, ifExists)
        count()
        start()
        news.value += 1
    }

    suspend fun pause() {
        settings.set(Setting(paused, "true"))
        going.update { it.copy(isPaused = true, speed = null, secondsLeft = null, isWaiting = false) }
        runner.stop()
    }

    suspend fun goOn() {
        settings.forget(paused)
        going.update { it.copy(isPaused = false) }
        start()
    }

    suspend fun tryAgain() {
        for (it in waiting.some(batch, Step.Failed, Int.MAX_VALUE)) {
            if (it.isFolder && source.isTree(it.uri.toUri())) life.launch { walkAgain(it) }
        }
        waiting.move(batch, Step.Failed, Step.New)
        count()
        startIfNeeded()
        news.value += 1
    }

    /** What arrived completely stays there. `before` still sees what did not. */
    suspend fun cancel(before: suspend () -> Unit = {}) {
        for (it in readers.toList()) it.cancelAndJoin()
        runner.stop()
        before()
        val begun = waiting.begun(batch)
        val gone = waiting.all(batch)
        waiting.clear(batch)
        source.forget(waiting.needed(), gone)
        going.update { Going(reading = it.reading, to = it.to, isPaused = it.isPaused) }
        life.launch {
            for (it in begun) runCatching { sending().forget(it.address!!) }
            onNews()
        }
    }

    /** If all is over: what arrived is no news any more. What did not stays, it may be the only copy. */
    suspend fun clear() {
        if (!now.value.isOver) return
        val gone = waiting.over()
        waiting.clearDone(batch)
        source.forget(waiting.needed(), gone)
        going.update { it.copy(to = emptySet()) }
        count()
    }

    suspend fun list(most: Int = 200) =
        waiting.list(batch, most).map { OneGoing(it.path, it.step, it.why) }

    /** The server may be back: do not wait for the next try. */
    fun goAgain() {
        hurry.trySend(Unit)
        startIfNeeded()
    }

    /** Stops until [goAgain]. */
    suspend fun rest() = runner.stop()

    /**
     * Goes on with whatever waits. Photos only go when the phone says so, because it knows whether
     * there is Wi-Fi. What somebody chose goes at once.
     */
    fun start() {
        val isRunning = runner.isRunning
        if (batch == Batch.Mine || isRunning) runner.begin()
        if (!isRunning) stayAwake(false)
    }

    /** For work in the background: comes back when there is nothing more to do. */
    suspend fun finish() = try {
        runner.begin().join()
    } finally {
        if (batch == Batch.Photos) withContext(NonCancellable) { runner.stop() }
    }

    /** Is this phone still logged in? */
    private suspend fun run(): Boolean {
        // The phone can wake us before anybody looked at this.
        if (settings.get(paused) != null) return true
        try {
            waiting.move(batch, Step.Sending, Step.Ready)
            going.update { it.copy(isFull = false) }
            busy = 0
            isComparing = false
            coroutineScope {
                val clock = launch { watch() }
                val lines = List(LINES) { launch { line() } }
                lines.forEach { it.join() }
                clock.cancel()
            }
        } catch (_: LoggedOut) {
            onLoggedOut()
            return false
        } finally {
            onItsWay.clear()
            going.update { it.copy(speed = null, secondsLeft = null, isWaiting = false) }
        }
        source.forget(waiting.needed(), waiting.over())
        if (batch == Batch.Photos) waiting.clearDone(batch)
        count()
        onNews()
        return true
    }

    /** Takes one thing after the other. It ends when nobody else can bring more either. */
    private suspend fun line() {
        while (true) {
            val seen = news.value
            val work = turn.withLock { next()?.also { busy += 1 } }
            if (work == null) {
                if (turn.withLock { busy } == 0 && now.value.reading == null) {
                    news.value += 1
                    return
                }
                withTimeoutOrNull(1000) { news.first { it != seen } }
                continue
            }
            try {
                work()
            } finally {
                turn.withLock { busy -= 1 }
                news.value += 1
            }
        }
    }

    private suspend fun next(): (suspend () -> Unit)? {
        if (!isComparing) {
            val new = waiting.next(batch, Step.New, 0, Long.MAX_VALUE, Entries.MANY)
            if (new.isNotEmpty()) {
                isComparing = true
                return {
                    try {
                        compare(new)
                    } finally {
                        isComparing = false
                    }
                }
            }
        }
        val small = waiting.next(batch, Step.Ready, 0, BIG, max(1, (MOST_FILES * fill).toInt()))
        if (small.isNotEmpty()) {
            var bytes = 0L
            val bundle = small.distinctBy { it.path }.takeWhile {
                bytes += it.bytes
                bytes <= MOST_BYTES * fill || bytes == it.bytes
            }
            set(bundle, Step.Sending)
            return { sendBundle(bundle) }
        }
        val big = waiting.next(batch, Step.Ready, BIG + 1, Long.MAX_VALUE, 1).firstOrNull() ?: return null
        set(listOf(big), Step.Sending)
        return { sendBig(big) }
    }

    /** Folders are made, and nothing goes that is there already. */
    private suspend fun compare(some: List<Upload>) = orFail(some) {
        val (folders, files) = some.partition { it.isFolder }
        val sending = sending()
        val folder = some.first().folder
        if (folders.isNotEmpty()) {
            val tree = untilItWorks { sending.addTree(folder, folders.map { it.path }) }
            val failed = tree.failed.associate { folders[it.at] to it.why }
            set(folders.filter { it !in failed }, Step.Done)
            // Its files say it too, but an empty folder has none.
            for ((it, why) in failed) set(listOf(it), Step.Failed, why)
        }
        if (files.isNotEmpty()) {
            val there = untilItWorks { sending.compare(folder, files) }
            val same = there.same.map { files[it.toInt()] }
            val taken = there.taken.map { files[it.toInt()] }.filter { it.ifExists == IfExists.newVersion }
            set(same, Step.Same)
            set(taken, Step.Asked)
            set(files - same.toSet() - taken.toSet(), Step.Ready)
        }
    }

    private suspend fun sendBundle(bundle: List<Upload>) = orFail(bundle) {
        val began = System.nanoTime()
        val key = bundle.first().id
        val outcomes = untilItWorks({ onItsWay.remove(key) }) {
            var bytes = 0L
            sending().bundle(bundle) { count ->
                bytes += count
                sent.addAndGet(count)
                // The last bit is for the server, until it says that everything is saved.
                onItsWay[key] = bytes * 95 / 100
            }
        }
        learn(bundle, (System.nanoTime() - began) / 1_000_000)
        val (good, bad) = bundle.zip(outcomes).partition { (_, outcome) -> outcome.problem == null }
        onItsWay.remove(key)
        set(good.map(Pair<Upload, Outcome>::first), Step.Done)
        for ((it, outcome) in bad) set(listOf(it), Step.Failed, outcome.problem)
    }

    private suspend fun sendBig(first: Upload) = orFail(listOf(first)) {
        var upload = first
        untilItWorks({ onItsWay.remove(upload.id) }) {
            sending().big(
                upload,
                { address, arrived ->
                    hasAnswer()
                    upload = upload.copy(address = address, arrived = arrived)
                    waiting.arrived(upload.id, address, arrived)
                    onItsWay.remove(upload.id)
                }
            ) { count ->
                sent.addAndGet(count)
                onItsWay.merge(upload.id, count, Long::plus)
            }
        }
        set(listOf(upload), Step.Done)
    }

    /** Other ones go on, whatever happens to these. */
    private suspend fun orFail(some: List<Upload>, work: suspend () -> Unit) {
        try {
            work()
        } catch (error: Unreadable) {
            leaveOut(some, error)
        } catch (_: NotLoggedIn) {
            throw LoggedOut()
        } catch (error: Refused) {
            if (error.status == 401) throw LoggedOut()
            if (error.status == 507) waiting.failAll(batch, words(error)) else set(some, Step.Failed, words(error))
            if (error.status in setOf(403, 404)) onNoFolder(some.first().folder)
        }
    }

    /** One file cannot be read any more, or it is another one by now. The others of its bundle go again. */
    private suspend fun leaveOut(some: List<Upload>, error: Unreadable) {
        val (bad, good) = some.partition { it.id == error.id }
        onItsWay.remove(some.first().id)
        set(good, Step.Ready)
        for (it in bad) {
            // Its app may not know how big it is, or somebody still writes into it. A copy holds still.
            val now = source.look(it.uri.toUri())?.let {
                if (batch ==
                    Batch.Mine
                ) {
                    source.copy(it)
                } else {
                    source.measure(it)
                }
            }
            when {
                now?.bytes != null && ("${now.uri}" != it.uri || now.bytes != it.bytes || !source.isSame(it, now)) ->
                    waiting.changed(it.id, "${now.uri}", now.bytes, now.changedAt)

                // Deleted, so nobody misses it. If not, it is found again.
                batch == Batch.Photos -> {
                    photos.forget(it.uri)
                    set(listOf(it), Step.Skipped)
                }

                else -> set(listOf(it), Step.Failed, words(error))
            }
        }
    }

    /**
     * Without a connection it waits, however long that takes. The same thing can arrive twice that
     * way, because only the answer was lost. The server notices that and saves it once.
     */
    private suspend fun <T> untilItWorks(before: () -> Unit = {}, run: suspend () -> T): T {
        var tries = 0
        while (true) {
            try {
                return run().also { hasAnswer() }
            } catch (error: IOException) {
                if (error is Unreadable || error is NotLoggedIn || (error is Refused && error.isFinal)) throw error
            }
            before()
            fill = max(0.01, fill / 2)
            if (tries > 0) going.update { it.copy(isWaiting = true) }
            withTimeoutOrNull(min(1000L shl min(tries, 4), 10_000L)) { hurry.receive() }
            tries += 1
        }
    }

    private fun hasAnswer() = going.update { if (it.isWaiting) it.copy(isWaiting = false) else it }

    private fun learn(bundle: List<Upload>, millis: Long) {
        val factor = (GOOD_TIME.toDouble() / max(1, millis)).coerceIn(0.3, 2.0)
        // One that was not full says nothing about a bigger one.
        val isFull = bundle.size >= MOST_FILES * fill * 0.9 || bundle.sumOf { it.bytes } >= MOST_BYTES * fill * 0.7
        if (factor < 1 || isFull) fill = (fill * factor).coerceIn(0.01, 1.0)
    }

    private suspend fun sending() = Sending(api(), source, piece)

    private suspend fun set(some: List<Upload>, step: Step, why: String? = null) {
        for (part in some.chunked(Entries.MANY)) waiting.set(part.map { it.id }, step, why)
    }

    private suspend fun count() {
        val steps = waiting.count(batch).associateBy { it.step }
        fun of(vararg some: Step, what: (StepCount) -> Long) = some.sumOf { steps[it]?.let(what) ?: 0L }
        fun files(step: Step) = of(step) { it.files.toLong() }.toInt()
        val over = arrayOf(Step.Done, Step.Same, Step.Skipped)
        val taken = files(Step.Asked)
        val asked = if (taken > 0) waiting.some(batch, Step.Asked, 4) else emptyList()
        going.update { old ->
            old.copy(
                all = steps.values.sumOf { it.files },
                done = files(Step.Done),
                same = files(Step.Same),
                skipped = files(Step.Skipped),
                failed = files(Step.Failed),
                taken = taken,
                takenNames = asked.map { it.path.substringAfterLast('/') },
                folders = waiting.countFolders(batch),
                bytes = of(*Step.entries.filter { it != Step.Failed }.toTypedArray()) { it.bytes },
                arrived = of(*over) { it.bytes } + of(Step.Ready, Step.Sending) { it.arrived } + onItsWay.values.sum()
            )
        }
    }

    /** Counts what arrived, how fast it is and how long it still takes. */
    private suspend fun watch() {
        val meter = Meter(sent.get(), now.value.finished)
        var turns = 0
        while (true) {
            repeat(4) {
                delay(250)
                count()
            }
            // What arrived already shows in the folder.
            if (++turns % 5 == 0) life.launch { onNews() }
            val new = meter.look(now.value, sent.get())
            going.update { it.copy(speed = new.speed, secondsLeft = new.secondsLeft) }
        }
    }

    private companion object {
        /** Bigger ones go alone, and go on where they stopped. */
        const val BIG = 8L * 1024 * 1024

        /** Small ones go together, up to what the server takes at once. */
        const val MOST_FILES = 500
        const val MOST_BYTES = 30L * 1024 * 1024

        /** So many things are on their way at the same moment. */
        const val LINES = 4

        /** A bundle should take about so long: then the time left is right, and little is lost if it breaks. */
        const val GOOD_TIME = 2000L
    }
}
