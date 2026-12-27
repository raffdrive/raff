package app.raffdrive.phone

import androidx.core.net.toUri
import app.raffdrive.files.Files
import app.raffdrive.login.Login
import app.raffdrive.store.Batch
import app.raffdrive.store.Entry
import app.raffdrive.store.Store
import app.raffdrive.uploads.Source
import app.raffdrive.uploads.Uploads
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * What other apps write into our files. Each lies on this phone first, in a folder whose name says which
 * file it is. So it also goes up if the phone closes us before the other app is done.
 */
class Written(
    private val files: Files,
    private val login: Login,
    private val store: Store,
    private val source: Source,
    private val uploads: Uploads,
    private val life: CoroutineScope,
    private val onNew: (folder: String) -> Unit
) {
    /** What was written a moment ago. Whoever opens it again sees that, also before it is on the server. */
    private val newest = ConcurrentHashMap<String, File>()
    private val turn = Mutex()

    /** The folders that this process takes care of already. */
    private val here = ConcurrentHashMap.newKeySet<String>()

    operator fun get(id: String): File? = newest[id]

    fun forget(id: String, file: File) {
        newest.remove(id, file)
    }

    fun place(item: Entry): File = source.place(item.name, "$OWN${item.id} ").also { here += it.parentFile!!.name }

    /** So far nobody wrote anything into it. */
    fun markAsOld(file: File) {
        file.setLastModified(LONG_AGO)
    }

    /** The other app is done with it. */
    suspend fun send(id: String, file: File): Unit = turn.withLock {
        if (file.lastModified() == LONG_AGO) {
            file.parentFile?.deleteRecursively()
            return@withLock
        }
        val item = files.these(listOf(id)).firstOrNull()
        val folder = item?.folder
        if (folder == null) {
            // Deleted while somebody still wrote into it. Their work goes to their own files instead of nowhere.
            login.accountOnceKnown()?.let { uploads.add(it.folder, listOf(file.toUri()), isBorrowed = true) }
            return@withLock
        }
        // It may have another name by now.
        val now = File(file.parentFile, item.name)
        if (now != file) file.renameTo(now)
        newest[id] = now
        uploads.addOwn(folder, now)
        onNew(folder)
    }

    /** Nobody says when the other app is done with this one. Whenever it stops for a while, what is there goes. */
    suspend fun watch(id: String, file: File) {
        var seen = file.lastModified()
        var pauses = 0
        while (pauses < LONGEST) {
            delay(PAUSE)
            if (!file.exists()) return
            val at = file.lastModified()
            if (at != seen) {
                seen = at
                pauses = 0
                continue
            }
            pauses += 1
            if (at == LONG_AGO) continue
            // First this: what comes while we copy counts as new again.
            markAsOld(file)
            seen = LONG_AGO
            val copy = source.place(file.name)
            file.copyTo(copy)
            send(id, copy)
        }
        file.parentFile?.deleteRecursively()
    }

    /** What was left from the last time. The other app can still be writing into it. */
    suspend fun goOn() {
        val known = store.waiting().all(Batch.Mine).toSet()
        for (folder in source.placesOf(OWN)) {
            val file = folder.listFiles()?.firstOrNull()
            if (file == null || "${file.toUri()}" in known || !here.add(folder.name)) continue
            life.launch { watch(folder.name.removePrefix(OWN).substringBefore(' '), file) }
        }
    }

    fun forgetAll() {
        source.placesOf(OWN).forEach { it.deleteRecursively() }
        newest.clear()
    }

    private companion object {
        const val OWN = "own "

        /** A file with this date is one that nobody wrote into. */
        const val LONG_AGO = 1_000_000_000_000L
        const val PAUSE = 10_000L

        /** After so many pauses, nothing more comes: ten minutes. */
        const val LONGEST = 60
    }
}
