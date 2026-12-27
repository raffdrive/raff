package app.raffdrive.uploads

import android.Manifest.permission.ACCESS_MEDIA_LOCATION
import android.content.ContentResolver
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.storage.StorageManager
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import androidx.core.net.toFile
import androidx.core.net.toUri
import app.raffdrive.store.Upload
import java.io.File
import java.io.FileInputStream
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.ConcurrentHashMap

/** What there is to know about a file on this phone before it goes. */
data class Picked(val uri: Uri, val path: String, val isFolder: Boolean, val bytes: Long?, val changedAt: Long?) {
    /** Then it cannot go: an empty file would arrive instead of this one. */
    val hasNoSize get() = !isFolder && bytes == null
}

/** It was moved, changed or deleted on this phone since it was picked. */
class Unreadable(val id: Long, cause: Throwable? = null) : IOException(cause)

/** Files on this phone, wherever they come from: other apps, the memory card, or our own copies. */
class Source(private val context: Context) {
    private val resolver = context.contentResolver

    /** Our copies of what other apps lend us only for a moment. */
    private val outbox = File(context.filesDir, "outbox")

    /** Kept a moment ago, and nobody waits for them yet: they are still being read. */
    private val coming = ConcurrentHashMap.newKeySet<String>()

    fun look(uri: Uri): Picked? {
        if (uri.scheme == ContentResolver.SCHEME_FILE) {
            val file = uri.toFile()
            return if (file.isFile) Picked(uri, file.name, false, file.length(), file.lastModified()) else null
        }
        return runCatching {
            resolver.query(uri, null, null, null, null)?.use { row ->
                if (!row.moveToFirst()) return null
                fun <T> read(name: String, get: (Int) -> T) =
                    row.getColumnIndex(name).takeIf { it >= 0 && !row.isNull(it) }?.let(get)
                val name = read(OpenableColumns.DISPLAY_NAME, row::getString) ?: uri.lastPathSegment ?: return null
                val changed = read(Document.COLUMN_LAST_MODIFIED, row::getLong)
                    ?: read("date_modified", row::getLong)?.let { it * 1000 }
                val bytes = read(OpenableColumns.SIZE, row::getLong)?.takeIf { it >= 0 }
                Picked(uri, clean(name), false, bytes, changed?.takeIf { it > 0 })
            }
        }.getOrNull()
    }

    /** A whole folder that somebody picked, and not something in it. */
    fun isTree(uri: Uri) = DocumentsContract.isTreeUri(uri) && !DocumentsContract.isDocumentUri(context, uri)

    fun nameOf(tree: Uri) =
        look(DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree)))?.path

    /** Not every phone remembers more than seconds. What nobody knows is no difference. */
    fun isSame(upload: Upload, now: Picked): Boolean {
        val (before, after) = upload.changedAt to now.changedAt
        if (before != null && after != null) return before / 1000 == after / 1000
        return now.bytes == null || now.bytes == upload.bytes
    }

    /** A folder that somebody picked, with everything in it, a few hundred at a time. `onClosed` hears what did not open. */
    fun walk(tree: Uri, name: String, onClosed: (path: String) -> Unit): Sequence<Picked> = sequence {
        val top = DocumentsContract.getTreeDocumentId(tree)
        yield(Picked(DocumentsContract.buildDocumentUriUsingTree(tree, top), name, true, null, null))
        val folders = ArrayDeque(listOf(top to name))
        while (folders.isNotEmpty()) {
            val (id, path) = folders.removeFirst()
            for (it in children(tree, id) { onClosed(path) }) {
                val inside = it.copy(path = "$path/${it.path}")
                yield(inside)
                if (it.isFolder) folders += DocumentsContract.getDocumentId(it.uri) to inside.path
            }
        }
    }

    private fun children(tree: Uri, id: String, onClosed: () -> Unit): List<Picked> {
        val asked = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED
        )
        val from = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val all = ArrayList<Picked>()
        repeat(PATIENCE) {
            all.clear()
            try {
                val isLoading = resolver.query(from, asked, null, null, null)!!.use { row ->
                    while (row.moveToNext()) {
                        val uri = DocumentsContract.buildDocumentUriUsingTree(tree, row.getString(0))
                        val isFolder = row.getString(2) == Document.MIME_TYPE_DIR
                        val bytes = if (row.isNull(3)) null else row.getLong(3)
                        all += Picked(uri, clean(row.getString(1)), isFolder, bytes, row.getLong(4).takeIf { it > 0 })
                    }
                    row.extras?.getBoolean(DocumentsContract.EXTRA_LOADING) == true
                }
                if (!isLoading) return all
            } catch (error: RuntimeException) {
                Log.i("Raff", "a folder does not open", error) // whatever the other app threw at us
                onClosed()
                return all
            }
            // Another cloud is still asking its server what is in there.
            Thread.sleep(1000)
        }
        onClosed()
        return all
    }

    /** A name is never a way to somewhere else. */
    private fun clean(name: String) = name.replace('/', '_').ifBlank { "_" }

    /** So the file can still be read after a restart of the phone. Phones only keep so many of these. */
    fun keep(uri: Uri): Boolean {
        if (resolver.persistedUriPermissions.size >= MOST_KEPT) return false
        coming += "$uri"
        return runCatching { resolver.takePersistableUriPermission(uri, READ) }.isSuccess
    }

    /**
     * What nobody waits for any more goes: our copies, and what we may read. Another app can still be
     * writing into the other ones, so they get a day. What it writes into our own files is not our business here.
     */
    fun forget(needed: Collection<String>, gone: Collection<String>) {
        val still = needed.toSet()
        val trees = still.mapNotNull { treeOf(it.toUri()) }.toSet()
        coming -= still + trees
        for (kept in resolver.persistedUriPermissions) {
            if ("${kept.uri}" !in still && "${kept.uri}" !in trees && "${kept.uri}" !in coming) {
                runCatching { resolver.releasePersistableUriPermission(kept.uri, READ) }
            }
        }
        val over = gone.toSet() - still
        val yesterday = System.currentTimeMillis() - 24 * 60 * 60 * 1000
        for (folder in outbox.listFiles().orEmpty()) {
            val inside = folder.listFiles().orEmpty().map { "${it.toUri()}" }
            val isOld = ' ' !in folder.name && folder.lastModified() < yesterday && inside.none { it in still }
            if (isOld || inside.any { it in over }) folder.deleteRecursively()
        }
    }

    private fun treeOf(uri: Uri) = uri.takeIf(DocumentsContract::isTreeUri)
        ?.let { "${DocumentsContract.buildTreeDocumentUri(it.authority, DocumentsContract.getTreeDocumentId(it))}" }

    /** Another app lends us the file only until we are closed. A copy waits for as long as it takes. */
    fun copy(picked: Picked): Picked {
        if (picked.uri.scheme == ContentResolver.SCHEME_FILE && picked.uri.toFile().startsWith(outbox)) return picked
        val size = picked.bytes ?: 0
        if (room() < size + ROOM_LEFT) return picked
        val file = place(picked.path.substringAfterLast('/'))
        return try {
            resolver.openInputStream(picked.uri)?.use { from -> file.outputStream().use(from::copyTo) } ?: return picked
            val changedAt = picked.changedAt ?: System.currentTimeMillis()
            file.setLastModified(changedAt)
            picked.copy(uri = file.toUri(), bytes = file.length(), changedAt = changedAt)
        } catch (_: IOException) {
            file.delete()
            picked
        } catch (_: SecurityException) {
            file.delete()
            picked
        }
    }

    /** Some apps do not say how big a file is, or say 0 instead. A copy knows. */
    fun withSize(picked: Picked): Picked = when {
        picked.isFolder || (picked.bytes ?: 0) > 0 -> picked
        picked.bytes == 0L && isEmpty(picked.uri) -> picked
        else -> copy(picked)
    }

    private fun isEmpty(uri: Uri) =
        runCatching { resolver.openInputStream(uri)?.use(InputStream::read) }.getOrNull() == -1

    /** How big it really is, whatever the phone says. */
    fun measure(picked: Picked): Picked {
        val bytes = runCatching {
            resolver.openInputStream(original(picked.uri))!!.use { from ->
                val piece = ByteArray(64 * 1024)
                generateSequence { from.read(piece).takeIf { it >= 0 } }.sumOf(Int::toLong)
            }
        }
        return picked.copy(bytes = bytes.getOrNull())
    }

    /** With what the phone would clear away for us. */
    private fun room() = runCatching {
        val storage = context.getSystemService(StorageManager::class.java)
        storage.getAllocatableBytes(storage.getUuidForPath(context.filesDir))
    }.getOrDefault(0)

    /** Each in a folder of its own, so it keeps its name. */
    fun place(name: String, whose: String = ""): File =
        File(File(outbox, "$whose${System.nanoTime()}").apply { mkdirs() }, name)

    fun placesOf(whose: String): List<File> = outbox.listFiles().orEmpty().filter {
        whose.isNotEmpty() &&
            it.name.startsWith(whose)
    }

    /** All of it from this byte on. */
    fun open(id: Long, uri: Uri, from: Long = 0): InputStream = try {
        val stream = if (uri.scheme == ContentResolver.SCHEME_FILE) {
            FileInputStream(uri.toFile())
        } else {
            resolver.openInputStream(original(uri)) ?: throw Unreadable(id)
        }
        val isFile = stream is FileInputStream
        if (isFile && from > 0) stream.channel.position(stream.channel.position() + from) else skip(stream, from)
        stream
    } catch (error: IOException) {
        throw Unreadable(id, error)
    } catch (error: RuntimeException) {
        throw Unreadable(id, error) // whatever the other app threw at us
    }

    /** The phone takes out where a photo was taken, unless somebody allowed us to see that. */
    private fun original(uri: Uri): Uri {
        val isAllowed = Build.VERSION.SDK_INT >= 29 && uri.authority == MediaStore.AUTHORITY &&
            context.checkSelfPermission(ACCESS_MEDIA_LOCATION) == PackageManager.PERMISSION_GRANTED
        return if (isAllowed) MediaStore.setRequireOriginal(uri) else uri
    }

    private fun skip(stream: InputStream, count: Long) {
        var left = count
        while (left > 0) {
            val done = stream.skip(left)
            if (done <= 0) throw IOException("shorter than before")
            left -= done
        }
    }

    private companion object {
        const val READ = android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION

        /** Old phones keep 128 and then forget the first ones without a word. */
        const val MOST_KEPT = 100
        const val ROOM_LEFT = 500_000_000L

        /** So many seconds, a folder may take to open. */
        const val PATIENCE = 60
    }
}
