package app.raffdrive.files

import app.raffdrive.net.Api
import app.raffdrive.net.NoRoom
import app.raffdrive.net.Refused
import app.raffdrive.net.bring
import app.raffdrive.net.contentOf
import app.raffdrive.store.Entry
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Whole files on this phone: what somebody opened, and what somebody wants to keep here. A version
 * never changes, so once it is here it is good for ever. Of the opened ones, those that nobody needed
 * for longest go first. The kept ones stay.
 */
class Copies(
    private val opened: File,
    private val kept: File,
    private val api: () -> Api,
    private val most: Long = 500_000_000,
    /** Throws if there is no room for so many bytes. */
    private val makeRoom: (File, Long) -> Unit = { _, _ -> }
) {
    private val turns = ConcurrentHashMap<String, Mutex>()

    private fun File.placeOf(item: Entry) = resolve(item.version ?: item.id)

    /** The file, if it is here already. */
    fun have(item: Entry): File? = kept.have(item) ?: opened.have(item)?.also {
        it.parentFile?.setLastModified(System.currentTimeMillis())
    }

    fun haveVersion(version: String?): File? = version?.let {
        listOf(kept, opened).firstNotNullOfOrNull { home -> home.resolve(it).listFiles()?.firstOrNull() }
    }

    fun isKept(item: Entry) = kept.have(item) != null

    private fun File.have(item: Entry): File? {
        val file = placeOf(item).resolve(item.name)
        if (file.isFile) return file
        // It may have got another name since then.
        val old = placeOf(item).listFiles()?.firstOrNull() ?: return null
        return file.takeIf { old.renameTo(it) }
    }

    /** Brings it here, and goes on where it stopped the last time. `tell` hears how many bytes are here. */
    suspend fun get(item: Entry, tell: (Long) -> Unit = {}): File = turn(item) {
        have(item) ?: opened.bring(item, tell).also { tidy(opened.placeOf(item)) }
    }

    /** The same, but it stays until somebody does not want it here any more. */
    suspend fun keep(item: Entry, tell: (Long) -> Unit = {}): File = turn(item) {
        kept.have(item)?.let { return@turn it }
        if (opened.have(item) != null) {
            kept.mkdirs()
            opened.placeOf(item).renameTo(kept.placeOf(item))
        }
        kept.have(item) ?: kept.bring(item, tell)
    }

    /** Nothing else has to stay. */
    suspend fun keepOnly(items: Collection<Entry>) = withContext(Dispatchers.IO) {
        val wanted = items.flatMapTo(HashSet()) { listOf(kept.placeOf(it).name, kept.partOf(it).name) }
        for (it in kept.listFiles().orEmpty()) if (it.name !in wanted) it.deleteRecursively()
    }

    private suspend fun turn(item: Entry, get: suspend () -> File) = withContext(Dispatchers.IO) {
        turns.getOrPut(item.version ?: item.id) { Mutex() }.withLock { get() }
    }

    private fun File.partOf(item: Entry) = resolve("${placeOf(item).name}.part")

    private suspend fun File.bring(item: Entry, tell: (Long) -> Unit): File {
        mkdirs()
        makeRoom(this, item.bytes)
        val part = partOf(item)
        val address = api().contentOf(item.id, item.version)
        var tries = 0
        while (part.length() < item.bytes || !part.exists()) {
            val before = part.length()
            try {
                api().bring(address, before, { FileOutputStream(part, it) }, tell)
                if (part.length() < item.bytes) throw IOException("it ended too early")
            } catch (error: IOException) {
                currentCoroutineContext().ensureActive()
                // As long as something arrives, it is only a bad connection.
                tries = if (part.length() > before) 0 else tries + 1
                if (error is Refused || error is NoRoom || tries > 2) throw error
                delay(1000)
            }
        }
        val file = placeOf(item).apply { mkdirs() }.resolve(item.name)
        if (part.length() != item.bytes || !part.renameTo(file)) {
            part.delete()
            throw IOException("not the file that it should be")
        }
        return file
    }

    private fun tidy(newest: File) {
        val all = opened.listFiles().orEmpty().sortedByDescending { it.lastModified() }
        // Another app can still be reading what it got a moment ago.
        val justNow = System.currentTimeMillis() - 10 * 60_000
        var bytes = 0L
        for (place in all) {
            bytes += place.listFiles().orEmpty().sumOf { it.length() } + place.length()
            if (bytes > most && place != newest && place.lastModified() < justNow) place.deleteRecursively()
        }
    }

    fun forgetAll() {
        opened.deleteRecursively()
        kept.deleteRecursively()
    }
}
