package app.raffdrive.uploads

import android.net.Uri
import androidx.core.net.toUri
import app.raffdrive.api.models.IfExists
import app.raffdrive.api.models.Outcome
import app.raffdrive.login.NotLoggedIn
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.store.Batch
import app.raffdrive.store.Entries
import app.raffdrive.store.Setting
import app.raffdrive.store.Step
import app.raffdrive.store.StepCount
import app.raffdrive.store.Store
import app.raffdrive.store.Upload
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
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

/** What there is to say about all uploads of one [Batch]. */
data class Going(
    val all: Int = 0,
    val done: Int = 0,
    val same: Int = 0,
    val skipped: Int = 0,
    val failed: Int = 0,
    /** These have the name of something that is there. Somebody has to say what happens. */
    val taken: Int = 0,
    val takenNames: List<String> = emptyList(),
    /** So many folders are there now. */
    val folders: Int = 0,
    val bytes: Long = 0,
    val arrived: Long = 0,
    /** Bytes in a second. */
    val speed: Long? = null,
    val secondsLeft: Long? = null,
    /** So many files were found, and there may be more. */
    val reading: Int? = null,
    val isPaused: Boolean = false,
    /** The server does not answer. It goes on by itself. */
    val isWaiting: Boolean = false
) {
    val isShown get() = all + folders > 0 || reading != null
    val finished get() = done + same + skipped + failed

    /** Everything is done, and only the last sentence is still there. */
    val isOver get() = isShown && reading == null && finished >= all

    /** From 0 to 1. How long it takes goes by the bytes, and a little for every file, however small. */
    val part: Float
        get() {
            val cost = bytes + (all - failed) * PER_FILE
            return if (cost <= 0) 1f else ((arrived + (finished - failed) * PER_FILE).toFloat() / cost).coerceIn(0f, 1f)
        }

    companion object {
        const val PER_FILE = 20_000L
    }
}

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
    private val stayAwake: (hasNewRules: Boolean) -> Unit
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
    private var running: Deferred<Unit>? = null

    /** More came, maybe after the last line looked. */
    @Volatile private var isWanted = false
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
    }

    private fun startIfNeeded() {
        if (now.value.let { it.isShown && !it.isOver }) start()
    }

    /** With other rules for when it may go. */
    suspend fun beginAgain() {
        stop()
        if (now.value.let { it.isShown && !it.isOver }) stayAwake(true)
    }

    /** Uploads these files into this folder, but nothing that is there already. */
    suspend fun add(folder: String, uris: List<Uri>, isBorrowed: Boolean = false) = reading {
        val picked = uris.mapNotNull(source::look).map { it to (isBorrowed || !source.keep(it.uri)) }
        // Two files from different places can have the same name. Whoever picked both wants both.
        val twins = picked.groupingBy { (it, _) -> it.path }.eachCount().filterValues { it > 1 }.keys
        fun toUpload(it: Picked) =
            upload(folder, it, if (it.path in twins) IfExists.keepBoth else IfExists.newVersion)
        val (copied, kept) = picked.partition { (it, isCopied) -> isCopied || it.bytes == null }
        if (kept.isNotEmpty()) put(kept.map { (it, _) -> toUpload(it) })
        for (some in copied.chunked(20)) put(some.map { (it, _) -> toUpload(source.copy(it)) })
    }

    /** A whole folder, with everything in it. */
    suspend fun addTree(folder: String, tree: Uri) = reading {
        source.keep(tree)
        source.walk(tree).chunked(200).forEach { some -> put(some.map { upload(folder, it) }) }
    }

    /** Something that is a file already, and that nobody else touches. */
    suspend fun addOwn(folder: String, files: List<Upload>) = put(files.map { it.copy(batch = batch, folder = folder) })

    private fun upload(folder: String, it: Picked, ifExists: IfExists = IfExists.newVersion) = Upload(
        batch = batch,
        uri = "${it.uri}",
        folder = folder,
        path = it.path,
        isFolder = it.isFolder,
        bytes = it.bytes ?: 0,
        changedAt = it.changedAt,
        ifExists = ifExists
    )

    private suspend fun reading(read: suspend () -> Unit) {
        if (now.value.isOver) clear()
        going.update { it.copy(reading = it.reading ?: 0) }
        try {
            read()
        } finally {
            going.update { it.copy(reading = null) }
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
        stop()
    }

    suspend fun goOn() {
        settings.forget(paused)
        going.update { it.copy(isPaused = false) }
        start()
    }

    suspend fun tryAgain() {
        waiting.move(batch, Step.Failed, Step.New)
        count()
        startIfNeeded()
        news.value += 1
    }

    /** What arrived completely stays there. */
    suspend fun cancel() {
        stop()
        val begun = waiting.begun(batch)
        clear()
        life.launch {
            for (it in begun) runCatching { Sending(api(), source).forget(it.address!!) }
            onNews()
        }
    }

    suspend fun clear() {
        stop()
        waiting.clear(batch)
        source.forget(waiting.needed())
        going.update { Going(reading = it.reading, isPaused = it.isPaused) }
    }

    /** Why these did not work. */
    suspend fun failed() = waiting.some(batch, Step.Failed, 200)

    /** The network is back: do not wait for the next try. */
    fun lookAgain() {
        hurry.trySend(Unit)
    }

    private suspend fun stop() = synchronized(this) { running }?.cancelAndJoin()

    /**
     * Goes on with whatever waits. Photos only go when the phone says so, because it knows whether
     * there is Wi-Fi. What somebody chose goes at once.
     */
    fun start() {
        val isRunning = synchronized(this) { running != null }
        if (batch == Batch.Mine || isRunning) begin()
        if (!isRunning) stayAwake(false)
    }

    /** For work in the background: comes back when there is nothing more to do. */
    suspend fun finish() = try {
        begin().join()
    } finally {
        if (batch == Batch.Photos) withContext(NonCancellable) { stop() }
    }

    private fun begin(): Deferred<Unit> = synchronized(this) {
        isWanted = true
        running ?: life.async { runAll() }.also { running = it }
    }

    private suspend fun runAll() {
        try {
            do {
                val isLoggedIn = run()
            } while (synchronized(this) { (isWanted && isLoggedIn).also { if (!it) running = null } })
        } finally {
            synchronized(this) { running = null }
        }
    }

    /** Is this phone still logged in? */
    private suspend fun run(): Boolean {
        isWanted = false
        if (now.value.isPaused) return true
        try {
            waiting.move(batch, Step.Sending, Step.Ready)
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
        if (batch == Batch.Photos) waiting.clearDone(batch)
        count()
        source.forget(waiting.needed())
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
                return { compare(new) }
            }
        }
        val small = waiting.next(batch, Step.Ready, 0, BIG, max(1, (MOST_FILES * fill).toInt()))
        if (small.isNotEmpty()) {
            var bytes = 0L
            val bundle = small.takeWhile {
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
        try {
            val (folders, files) = some.partition { it.isFolder }
            val sending = Sending(api(), source)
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
        } finally {
            isComparing = false
        }
    }

    private suspend fun sendBundle(bundle: List<Upload>) = orFail(bundle) {
        val began = System.nanoTime()
        val key = bundle.first().id
        val outcomes = untilItWorks({ onItsWay.remove(key) }) {
            var bytes = 0L
            Sending(api(), source).bundle(bundle) { count ->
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
            Sending(api(), source).big(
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
        }
    }

    /** One file cannot be read any more, or it is another one by now. The others of its bundle go again. */
    private suspend fun leaveOut(some: List<Upload>, error: Unreadable) {
        val (bad, good) = some.partition { it.id == error.id }
        onItsWay.remove(some.first().id)
        set(good, Step.Ready)
        for (it in bad) {
            val now = source.look(it.uri.toUri())
            val isOther = now?.bytes != null && now.bytes != it.bytes
            when {
                isOther -> waiting.changed(it.id, now.bytes, now.changedAt)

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
                if (error is Unreadable || error is NotLoggedIn || (error is Refused && isFinal(error))) throw error
            }
            before()
            fill = max(0.01, fill / 2)
            if (tries > 0) going.update { it.copy(isWaiting = true) }
            withTimeoutOrNull(min(1000L shl min(tries, 4), 10_000L)) { hurry.receive() }
            tries += 1
        }
    }

    private fun hasAnswer() = going.update { if (it.isWaiting) it.copy(isWaiting = false) else it }

    /** Asking again would not change this answer. */
    private fun isFinal(error: Refused) =
        (error.status < 500 || error.status == 507) && error.status !in setOf(423, 429)

    private fun learn(bundle: List<Upload>, millis: Long) {
        val factor = (GOOD_TIME.toDouble() / max(1, millis)).coerceIn(0.3, 2.0)
        // One that was not full says nothing about a bigger one.
        val isFull = bundle.size >= MOST_FILES * fill * 0.9 || bundle.sumOf { it.bytes } >= MOST_BYTES * fill * 0.7
        if (factor < 1 || isFull) fill = (fill * factor).coerceIn(0.01, 1.0)
    }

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

    /** Counts how fast it is and how long it still takes. */
    private suspend fun watch() {
        var last = sent.get()
        var lastFiles = now.value.finished
        var speed = 0.0
        var perSecond = 0.0
        // The first second only fills the memory of the phone, and says nothing about the connection.
        var seconds = -1
        var turns = 0
        while (true) {
            repeat(4) {
                delay(250)
                count()
            }
            // What arrived already shows in the folder.
            if (++turns % 5 == 0) life.launch { onNews() }
            val going = now.value
            val bytes = sent.get() - last
            val files = max(0, going.finished - lastFiles)
            last += bytes
            lastFiles = going.finished
            if (going.isWaiting) {
                this.going.update { it.copy(speed = null, secondsLeft = null) }
                continue
            }
            seconds += 1
            if (seconds == 0) continue
            val weight = 1.0 / min(seconds, 10)
            speed += (bytes - speed) * weight
            perSecond += (bytes + files * Going.PER_FILE - perSecond) * weight
            if (seconds < 3) continue
            val left = going.bytes - going.arrived + (going.all - going.finished) * Going.PER_FILE
            val time = if (perSecond > 0) (left / perSecond).toLong() else null
            this.going.update { it.copy(speed = speed.toLong(), secondsLeft = time?.takeIf { it < 30 * 86_400 }) }
        }
    }

    private class LoggedOut : Exception()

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
