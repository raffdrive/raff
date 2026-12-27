package app.raffdrive.downloads

import app.raffdrive.files.Copies
import app.raffdrive.files.Files
import app.raffdrive.going.Going
import app.raffdrive.going.Meter
import app.raffdrive.login.NotLoggedIn
import app.raffdrive.net.Api
import app.raffdrive.net.LoggedOut
import app.raffdrive.net.NoRoom
import app.raffdrive.net.Refused
import app.raffdrive.net.bring
import app.raffdrive.net.contentOf
import app.raffdrive.store.Download
import app.raffdrive.store.Entry
import app.raffdrive.store.Goal
import app.raffdrive.store.Step
import app.raffdrive.store.Store
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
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
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Everything that is on its way to this phone. Like uploads, what waits stands in the store, so it
 * goes on where it stopped after a lost network, a closed app or a restart of the phone.
 */
class Downloads(
    store: Store,
    private val files: Files,
    private val copies: Copies,
    private val outside: Outside,
    private val life: CoroutineScope,
    private val api: suspend () -> Api,
    private val words: (Throwable) -> String,
    private val onLoggedOut: suspend () -> Unit,
    /** A file is here to stay. */
    private val onKept: (Entry) -> Unit,
    /** The phone keeps the app awake as long as there is something to do. */
    private val stayAwake: () -> Unit
) {
    private val waiting = store.downloads()
    private val going = MutableStateFlow(Going())
    val now: StateFlow<Going> = going.asStateFlow()

    /** Counts up when something new is here to stay. */
    private val mutableNews = MutableStateFlow(0)
    val news = mutableNews.asStateFlow()

    /** So much is here of what is on its way right now. */
    private val onItsWay = ConcurrentHashMap<Download, Long>()
    private val moved = AtomicLong()

    private var running: Deferred<Unit>? = null

    /** More came, maybe after the last look. */
    @Volatile private var isWanted = false

    /** One of them is done, or more came. */
    private val more = Channel<Unit>(Channel.CONFLATED)
    private val hurry = MutableStateFlow(0)

    /** Somebody is logged in: what waits from the last time goes on. */
    suspend fun wakeUp() {
        count()
        if (waiting.areThere()) start()
    }

    /** Puts files and folders into the folder "Download" of the phone. */
    suspend fun save(items: List<Entry>) {
        clearIfOver()
        if (items.any { it.isFolder }) going.update { it.copy(reading = items.size) }
        try {
            val all = items.flatMap { item ->
                if (!item.isFolder) return@flatMap listOf(download(item, Goal.Save))
                val top = outside.freeFolder(item.name)
                files.below(item.id).filter { (_, it) -> !it.isFolder }
                    .map { (way, it) -> download(it, Goal.Save, "$top/$way".trimEnd('/')) }
            }
            put(all)
        } finally {
            going.update { it.copy(reading = null) }
            count()
        }
    }

    suspend fun saveVersion(item: Entry, version: String, bytes: Long) {
        clearIfOver()
        put(listOf(download(item.copy(version = version, bytes = bytes), Goal.Save)))
    }

    /** Brings files here to stay. */
    suspend fun keep(items: List<Entry>, isAsked: Boolean) {
        val coming = waiting.comingToStay().toSet()
        val new = items.filter { it.version !in coming }
        if (new.isEmpty()) return
        if (isAsked) clearIfOver()
        put(new.map { download(it, if (isAsked) Goal.Keep else Goal.Renew) })
    }

    private fun download(it: Entry, goal: Goal, folder: String = "") =
        Download(goal = goal, item = it.id, version = it.version, name = it.name, bytes = it.bytes, folder = folder)

    private suspend fun put(some: List<Download>) {
        waiting.add(some)
        count()
        start()
        more.trySend(Unit)
    }

    private suspend fun clearIfOver() {
        if (now.value.isOver) clear()
    }

    suspend fun failed() = waiting.failed(200)

    suspend fun tryAgain() {
        waiting.again(Step.Failed)
        count()
        start()
    }

    /** What is here already stays. */
    suspend fun clear() {
        stop()
        val begun = waiting.begun()
        waiting.clear()
        begun.forEach(outside::forget)
        onItsWay.clear()
        going.value = Going()
    }

    /** Nobody wants these here any more. */
    suspend fun stopKeeping() {
        stop()
        waiting.stopKeeping()
        count()
        wakeUp()
    }

    /** The network is back: do not wait for the next try. */
    fun lookAgain() {
        hurry.value += 1
    }

    private suspend fun stop() = synchronized(this) { running }?.cancelAndJoin()

    private fun start() {
        begin()
        stayAwake()
    }

    /** For work in the background: comes back when there is nothing more to do. */
    suspend fun finish() = begin().join()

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
        try {
            waiting.again(Step.Sending)
            coroutineScope {
                val clock = launch { watch() }
                bringAll()
                clock.cancel()
            }
        } catch (_: LoggedOut) {
            onLoggedOut()
            return false
        } finally {
            onItsWay.clear()
            going.update { it.copy(speed = null, secondsLeft = null, isWaiting = false) }
        }
        waiting.clearRenewed()
        count()
        mutableNews.value += 1
        return true
    }

    private suspend fun bringAll() = coroutineScope {
        val busy = AtomicInteger()
        while (true) {
            val next = if (busy.get() < LINES) waiting.next() else null
            if (next == null) {
                if (busy.get() == 0) break
                more.receive()
                continue
            }
            waiting.set(next.id, Step.Sending)
            busy.incrementAndGet()
            launch {
                bringOne(next)
                busy.decrementAndGet()
                more.trySend(Unit)
            }
        }
    }

    /** Other ones go on, whatever happens to this one. */
    private suspend fun bringOne(it: Download) {
        try {
            untilItWorks { if (it.goal == Goal.Save) save(it) else keep(it) }
            waiting.set(it.id, Step.Done)
        } catch (_: NotLoggedIn) {
            throw LoggedOut()
        } catch (error: IOException) {
            if (error is Refused && error.status == 401) throw LoggedOut()
            waiting.set(it.id, Step.Failed, words(error))
        }
        onItsWay.remove(it)
    }

    private suspend fun keep(it: Download) {
        val item = files.these(listOf(it.item)).firstOrNull()
        // Deleted, or another version is there by now. Then that one comes by itself.
        if (item == null || item.version != it.version) return
        copies.keep(item) { bytes -> tell(it, bytes) }
        onKept(item)
    }

    private suspend fun save(it: Download) {
        val place = waiting.placeOf(it.id)?.takeIf { place -> outside.lengthOf(place) != null }
            ?: outside.begin(it.folder, it.name, it.bytes).also { place -> waiting.begin(it.id, place) }
        val here = outside.lengthOf(place) ?: 0
        val copy = copies.haveVersion(it.version)
        if (here < it.bytes && copy != null) {
            outside.take(place, copy)
        } else if (here < it.bytes) {
            api().run { bring(contentOf(it.item, it.version), here, { outside.open(place, it) }) { n -> tell(it, n) } }
        }
        if (outside.lengthOf(place) != it.bytes) throw IOException("it ended too early")
        outside.finish(place)
    }

    private fun tell(it: Download, bytes: Long) {
        val before = onItsWay.put(it, bytes) ?: return
        moved.addAndGet(maxOf(0, bytes - before))
    }

    /** Without a connection it waits, however long that takes. */
    private suspend fun untilItWorks(run: suspend () -> Unit) {
        var tries = 0
        while (true) {
            try {
                run()
                return hasAnswer()
            } catch (error: IOException) {
                if (error is NoRoom || error is NotLoggedIn || (error is Refused && error.isFinal)) throw error
            }
            if (tries > 0) going.update { it.copy(isWaiting = true) }
            val seen = hurry.value
            withTimeoutOrNull(minOf(1000L shl minOf(tries, 4), 10_000L)) { hurry.first { it != seen } }
            tries += 1
        }
    }

    private fun hasAnswer() = going.update { if (it.isWaiting) it.copy(isWaiting = false) else it }

    private suspend fun count() {
        val steps = waiting.count().associateBy { it.step }
        fun files(step: Step) = steps[step]?.files ?: 0
        val done = steps[Step.Done]?.bytes ?: 0
        val here = onItsWay.entries.sumOf { (it, bytes) -> if (it.goal == Goal.Renew) 0 else bytes }
        going.update { old ->
            old.copy(
                all = steps.values.sumOf { it.files },
                done = files(Step.Done),
                failed = files(Step.Failed),
                saved = waiting.countSaved(),
                bytes = steps.values.sumOf { if (it.step == Step.Failed) 0 else it.bytes },
                arrived = done + here
            )
        }
    }

    /** Counts what arrived, how fast it is and how long it still takes. */
    private suspend fun watch() {
        val meter = Meter(moved.get(), now.value.finished)
        var turns = 0
        while (true) {
            repeat(4) {
                delay(250)
                count()
            }
            if (++turns % 5 == 0) mutableNews.value += 1
            val new = meter.look(now.value, moved.get())
            going.update { it.copy(speed = new.speed, secondsLeft = new.secondsLeft) }
        }
    }

    private companion object {
        /** So many files come at the same moment. */
        const val LINES = 4
    }
}
