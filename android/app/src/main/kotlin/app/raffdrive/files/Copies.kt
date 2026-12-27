package app.raffdrive.files

import app.raffdrive.net.Api
import app.raffdrive.net.Refused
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
 * Whole files on this phone: PDFs, and what another app opens. A version never changes, so once it is
 * here it is good for ever. The ones that nobody opened for longest go first.
 */
class Copies(private val home: File, private val api: () -> Api, private val most: Long = 500_000_000) {
    private val turns = ConcurrentHashMap<String, Mutex>()

    private fun placeOf(item: Entry) = home.resolve(item.version ?: item.id)

    /** The file, if it is here already. */
    fun have(item: Entry): File? {
        val file = placeOf(item).resolve(item.name)
        if (!file.isFile) {
            // It may have got another name since then.
            val old = placeOf(item).listFiles()?.firstOrNull() ?: return null
            if (!old.renameTo(file)) return null
        }
        placeOf(item).setLastModified(System.currentTimeMillis())
        return file
    }

    /** Brings it here, and goes on where it stopped the last time. `tell` hears how many bytes are here. */
    suspend fun get(item: Entry, tell: (Long) -> Unit = {}): File = withContext(Dispatchers.IO) {
        turns.getOrPut(item.version ?: item.id) { Mutex() }.withLock {
            have(item) ?: bring(item, tell).also { tidy(placeOf(item)) }
        }
    }

    private suspend fun bring(item: Entry, tell: (Long) -> Unit): File {
        placeOf(item).mkdirs()
        val part = home.resolve("${placeOf(item).name}.part")
        var tries = 0
        while (part.length() < item.bytes || !part.exists()) {
            val before = part.length()
            try {
                load(item, part, tell)
                if (part.length() < item.bytes) throw IOException("it ended too early")
            } catch (error: IOException) {
                currentCoroutineContext().ensureActive()
                // As long as something arrives, it is only a bad connection.
                tries = if (part.length() > before) 0 else tries + 1
                if (error is Refused || tries > 2) throw error
                delay(1000)
            }
        }
        val file = placeOf(item).resolve(item.name)
        if (part.length() != item.bytes || !part.renameTo(file)) {
            part.delete()
            throw IOException("not the file that it should be")
        }
        return file
    }

    private suspend fun load(item: Entry, part: File, tell: (Long) -> Unit) {
        val here = part.length()
        val asked = currentCoroutineContext()
        val address = api().contentOf(item)
        val request = api().request(address)
        if (here > 0) request.header("Range", "bytes=$here-")
        api().send(request.build()) { answer ->
            val isRest = answer.code == 206
            var bytes = if (isRest) here else 0
            FileOutputStream(part, isRest).use { out ->
                val piece = ByteArray(64 * 1024)
                val body = answer.body.byteStream()
                while (true) {
                    asked.ensureActive()
                    val count = body.read(piece)
                    if (count < 0) break
                    out.write(piece, 0, count)
                    bytes += count
                    tell(bytes)
                }
            }
        }
    }

    private fun tidy(newest: File) {
        val all = home.listFiles().orEmpty().sortedByDescending { it.lastModified() }
        var bytes = 0L
        for (place in all) {
            bytes += place.listFiles().orEmpty().sumOf { it.length() } + place.length()
            if (bytes > most && place != newest) place.deleteRecursively()
        }
    }

    fun forgetAll() {
        home.deleteRecursively()
    }
}

/** The address of what is in a file. */
fun Api.contentOf(item: Entry) =
    at("files/${item.id}/content").newBuilder().addQueryParameter("version", item.version).build()
