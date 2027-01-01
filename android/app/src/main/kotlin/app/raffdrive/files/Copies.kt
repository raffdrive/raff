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

    /** First the file and then its version, so an older one can be found. */
    private fun File.placeOf(item: Entry) = placeOf(item.id, item.version)

    /** The ID of a file in a zip is the way to it on the server. */
    private fun File.placeOf(id: String, version: String?) = resolve("${id.replace('/', '-')} $version")

    private fun File.versionsOf(id: String) = listFiles { it -> it.isDirectory && it.name.startsWith("$id ") }.orEmpty()

    /** The file, if it is here already. */
    fun have(item: Entry): File? = kept.have(item) ?: opened.have(item)?.also {
        it.parentFile?.setLastModified(System.currentTimeMillis())
    }

    fun haveVersion(id: String, version: String?): File? =
        listOf(kept, opened).firstNotNullOfOrNull { home -> home.placeOf(id, version).listFiles()?.firstOrNull() }

    /** What somebody keeps here, as it was before the last change. Better than nothing without a network. */
    private fun older(
        item: Entry
    ): File? = kept.versionsOf(item.id).firstNotNullOfOrNull { it.listFiles()?.firstOrNull() }

    fun isKept(item: Entry) = kept.have(item) != null

    private fun File.have(item: Entry): File? {
        val file = placeOf(item).resolve(item.name)
        // After a dead battery it can be shorter than it was.
        if (file.isFile) return file.takeIf { it.length() == item.bytes }
        // It may have got another name since then.
        val old = placeOf(item).listFiles()?.firstOrNull { it.length() == item.bytes } ?: return null
        return file.takeIf { old.renameTo(it) }
    }

    /** Brings it here, and goes on where it stopped the last time. `tell` hears how many bytes are here. */
    suspend fun get(item: Entry, tell: (Long) -> Unit = {}): File = turn(item) {
        have(item) ?: opened.bring(item, tell).also { tidy(opened.placeOf(item)) }
    }

    /** To look at. If the server does not answer, the one from before has to do. */
    suspend fun getOrOlder(item: Entry, tell: (Long) -> Unit = {}): File = try {
        get(item, tell)
    } catch (error: IOException) {
        if (error is Refused && error.isFinal) throw error
        older(item) ?: throw error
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

    /** Nothing else has to stay. An older version only goes when the new one is here. */
    suspend fun keepOnly(items: Collection<Entry>) = withContext(Dispatchers.IO) {
        val wanted = items.flatMapTo(HashSet()) { listOf(kept.placeOf(it).name, kept.partOf(it).name) }
        val coming = items.filterNot(::isKept).mapTo(HashSet()) { it.id }
        for (it in kept.listFiles().orEmpty()) {
            if (it.name !in wanted && it.name.substringBefore(' ') !in coming) it.deleteRecursively()
        }
    }

    private suspend fun turn(item: Entry, get: suspend () -> File) = withContext(Dispatchers.IO) {
        turns.getOrPut("${item.id} ${item.version}") { Mutex() }.withLock { get() }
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
                api().bring(address, before, { FileOutputStream(part, it) }, tell = tell)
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
        // Only what is really on the disk may count as here.
        FileOutputStream(part, true).use { it.fd.sync() }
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
