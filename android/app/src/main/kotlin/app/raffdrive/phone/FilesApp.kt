package app.raffdrive.phone

import android.content.Context
import android.content.res.AssetFileDescriptor
import android.database.Cursor
import android.database.MatrixCursor
import android.graphics.Point
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.OperationCanceledException
import android.os.ParcelFileDescriptor
import android.os.ParcelFileDescriptor.FileDescriptorDetachedException
import android.os.ParcelFileDescriptor.MODE_READ_ONLY
import android.os.storage.StorageManager
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Path
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import android.webkit.MimeTypeMap
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Level
import app.raffdrive.files.Lists
import app.raffdrive.files.may
import app.raffdrive.files.pictureOf
import app.raffdrive.files.split
import app.raffdrive.files.typeOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.explain
import app.raffdrive.uploads.Sending
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Raff in the Files app of the phone, and in every app that lets somebody open or save a file. The
 * phone calls the functions from threads of its own, so they may wait.
 */
class FilesApp : DocumentsProvider() {
    private val here: Context get() = context!!
    private val raff get() = here.raff
    private val files get() = raff.files

    /** What other apps wrote a moment ago. Whoever opens it again sees that, also before it is on the server. */
    private val written = ConcurrentHashMap<String, File>()
    private val turn = Mutex()
    private val askedAt = ConcurrentHashMap<String, Long>()

    /** A file or a folder, or one of the tops, which are no line of any folder. */
    private class Thing(val id: String, val name: String, val level: Level, val entry: Entry? = null)

    override fun onCreate() = true

    /** Waits for the answer. Other apps only understand one kind of trouble. */
    private fun <T> answer(signal: CancellationSignal? = null, work: suspend () -> T): T = try {
        runBlocking(Dispatchers.Default) {
            signal?.setOnCancelListener { cancel() }
            // Another app may still remember a file from before the lock.
            if (isLocked()) throw FileNotFoundException()
            work()
        }
    } catch (error: FileNotFoundException) {
        throw error
    } catch (error: IOException) {
        throw FileNotFoundException(here.resources.explain(error))
    } catch (_: CancellationException) {
        throw OperationCanceledException()
    }

    /** Behind the lock of the app there is no other door. */
    private suspend fun isLocked() = raff.choices.now.filterNotNull().first().isLocked

    override fun queryRoots(projection: Array<String>?): Cursor {
        val rows = MatrixCursor(projection ?: ROOT)
        rows.setNotificationUri(here.contentResolver, tops(here))
        wasAsked = true
        return if (runBlocking { isLocked() }) rows else answer { addRoots(rows) }
    }

    private suspend fun addRoots(rows: MatrixCursor): Cursor {
        val account = raff.login.accountOnceKnown() ?: return rows
        val drives = files.drivesOnceKnown()
        val mine = drives.find { it.isMine }
        fun add(id: String, about: Int, folder: String) = rows.newRow()
            .add(Root.COLUMN_ROOT_ID, id)
            .add(Root.COLUMN_DOCUMENT_ID, folder)
            .add(Root.COLUMN_TITLE, here.getString(R.string.app))
            .add(Root.COLUMN_SUMMARY, here.getString(about))
            .add(Root.COLUMN_ICON, R.mipmap.icon)
        add(MINE, R.string.my_files, account.folder)
            .add(Root.COLUMN_FLAGS, FLAGS or Root.FLAG_SUPPORTS_CREATE)
            .add(Root.COLUMN_AVAILABLE_BYTES, mine?.run { limitBytes?.let { maxOf(0, it - usedBytes) } })
        val isShared = drives.any { !it.isMine } || files.asItIs(SHARED)?.lines.orEmpty().isNotEmpty()
        if (isShared) add(SHARED, R.string.shared, SHARED).add(Root.COLUMN_FLAGS, FLAGS)
        return rows
    }

    private suspend fun find(id: String): Thing {
        val account = raff.login.accountOnceKnown() ?: throw FileNotFoundException()
        if (id == SHARED) return Thing(id, here.getString(R.string.shared), Level.view)
        if (id == account.folder) return Thing(id, here.getString(R.string.my_files), Level.owner)
        files.drivesOnceKnown().find { it.folder == id }?.let { return Thing(id, it.name, it.level) }
        val entry = files.these(listOf(id)).firstOrNull() ?: throw FileNotFoundException(id)
        return Thing(id, entry.name, entry.level, entry)
    }

    private suspend fun findEntry(id: String): Entry {
        // What another app wrote is on the server now, so this phone has to hear of it first.
        val sent = written[id]?.takeIf { !it.isFile }
        if (sent != null) files.askNow()
        return (find(id).entry ?: throw FileNotFoundException(id)).also { if (sent != null) written.remove(id, sent) }
    }

    private fun MatrixCursor.add(it: Thing) {
        val file = it.entry?.takeIf { entry -> !entry.isFolder }
        val mayEdit = may(it.level, Level.edit)
        val isPlaced = it.entry?.folder != null
        val flags = listOfNotNull(
            Document.FLAG_DIR_SUPPORTS_CREATE.takeIf { file == null && mayEdit },
            Document.FLAG_SUPPORTS_WRITE.takeIf { file != null && mayEdit && isPlaced },
            Document.FLAG_SUPPORTS_THUMBNAIL.takeIf { file != null && pictureOf(file, raff.login) != null },
            CHANGES.takeIf { mayEdit && isPlaced }
        ).fold(0, Int::or)
        val new = written[it.id]?.takeIf(File::isFile)
        newRow()
            .add(Document.COLUMN_DOCUMENT_ID, it.id)
            .add(Document.COLUMN_DISPLAY_NAME, it.name)
            .add(Document.COLUMN_MIME_TYPE, if (file == null) Document.MIME_TYPE_DIR else typeOf(file.name))
            .add(Document.COLUMN_SIZE, file?.run { new?.length() ?: bytes })
            .add(Document.COLUMN_LAST_MODIFIED, new?.lastModified() ?: it.entry?.changedAt)
            .add(Document.COLUMN_FLAGS, flags)
    }

    private fun MatrixCursor.add(it: Entry) = add(Thing(it.id, it.name, it.level, it))

    override fun queryDocument(documentId: String, projection: Array<String>?): Cursor = answer {
        MatrixCursor(projection ?: DOCUMENT).apply {
            add(find(documentId))
            setNotificationUri(here.contentResolver, inside(here, documentId))
        }
    }

    /**
     * What this phone knows comes at once, and then the server says what is new. Only a folder that
     * nobody opened yet has to wait: an empty one instead would be a lie, and some apps believe it.
     */
    override fun queryChildDocuments(
        parentDocumentId: String,
        projection: Array<String>?,
        sortOrder: String?
    ): Cursor = answer {
        val rows = MatrixCursor(projection ?: DOCUMENT)
        rows.setNotificationUri(here.contentResolver, inside(here, parentDocumentId))
        val extras = Bundle()
        try {
            if (!files.isKnown(parentDocumentId)) {
                val isThere = withTimeoutOrNull(PATIENCE) { load(parentDocumentId) } != null
                extras.putBoolean(DocumentsContract.EXTRA_LOADING, !isThere)
            } else if (isDue(parentDocumentId)) {
                files.inBackground { if (parentDocumentId == SHARED) load(SHARED) else files.askNow() }
            }
        } catch (error: IOException) {
            if (files.asItIs(parentDocumentId) == null) throw error
            extras.putString(DocumentsContract.EXTRA_INFO, here.resources.explain(error))
        }
        if (parentDocumentId == SHARED) {
            files.drivesOnceKnown().filter { !it.isMine }.forEach { rows.add(Thing(it.folder, it.name, it.level)) }
        }
        files.asItIs(parentDocumentId)?.lines?.forEach { rows.add(it.item) }
        rows.extras = extras
        rows
    }

    private suspend fun load(id: String) = if (id == SHARED) files.load(Lists.Shared) else files.load(id)

    /** Every answer makes the phone ask again, so the server hears only some of it. */
    private fun isDue(id: String): Boolean {
        val now = System.currentTimeMillis()
        val pause = if (id == SHARED) 30_000 else 3_000
        return (now - (askedAt[id] ?: 0) > pause).also { if (it) askedAt[id] = now }
    }

    override fun queryRecentDocuments(rootId: String, projection: Array<String>?): Cursor =
        some(rootId, projection) { files.asItIs(Lists.Recent.id)?.lines.orEmpty().map { it.item } }

    override fun querySearchDocuments(rootId: String, query: String, projection: Array<String>?): Cursor =
        some(rootId, projection) {
            // Without a network, what this phone knows has to do.
            raff.search.find(query).first { it.hasNames }.names.map { it.item }
        }

    private fun some(rootId: String, projection: Array<String>?, find: suspend () -> List<Entry>) = answer {
        val mine = files.drivesOnceKnown().find { it.isMine }?.id
        val rows = MatrixCursor(projection ?: DOCUMENT)
        find().filter { (it.drive == mine) == (rootId == MINE) }.forEach { rows.add(it) }
        rows
    }

    override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?) = answer(signal) {
        val item = findEntry(documentId)
        if (item.isFolder) throw FileNotFoundException(documentId)
        if (mode == "r") read(item) else write(item, mode)
    }

    private suspend fun read(item: Entry): ParcelFileDescriptor {
        written[item.id]?.let { new ->
            return try {
                ParcelFileDescriptor.open(new, MODE_READ_ONLY)
            } catch (_: FileNotFoundException) {
                read(findEntry(item.id))
            }
        }
        val file = raff.copies.have(item)
            ?: if (item.bytes <= SMALL) raff.copies.get(item) else return readFar(item)
        return ParcelFileDescriptor.open(file, MODE_READ_ONLY)
    }

    private fun readFar(item: Entry): ParcelFileDescriptor {
        val thread = HandlerThread("far file").apply { start() }
        return here.getSystemService(StorageManager::class.java).openProxyFileDescriptor(
            MODE_READ_ONLY,
            FarFile(raff.login.api, item, thread::quitSafely),
            Handler(thread.looper)
        )
    }

    /** The other app writes into a file on this phone. When it is done, that goes up as a new version. */
    private suspend fun write(item: Entry, mode: String): ParcelFileDescriptor {
        if (!may(item.level, Level.edit) || item.folder == null) throw FileNotFoundException(item.id)
        val file = raff.source.place(item.name)
        val isNew = mode == "w" || 't' in mode
        if (!isNew && (item.bytes > 0 || written.containsKey(item.id))) {
            read(item).use { old ->
                ParcelFileDescriptor.AutoCloseInputStream(old).use { from -> file.outputStream().use(from::copyTo) }
            }
        }
        val how = ParcelFileDescriptor.parseMode(mode)
        val opened = ParcelFileDescriptor.open(file, how, Handler(Looper.getMainLooper())) { error ->
            // Whatever is saved first also gets in line first.
            raff.life.launch(start = CoroutineStart.UNDISPATCHED) {
                when (error) {
                    null -> send(item.id, file)

                    // It works without the help of the phone, so nobody hears when it is done.
                    is FileDescriptorDetachedException -> {
                        waitUntilQuiet(file)
                        send(item.id, file)
                    }

                    // The other app broke in the middle of it.
                    else -> file.parentFile?.deleteRecursively()
                }
            }
        }
        // Emptied and closed again: then empty is what they saved.
        if (!isNew || item.bytes == 0L) file.setLastModified(LONG_AGO)
        return opened
    }

    private suspend fun waitUntilQuiet(file: File) {
        do {
            val before = file.length() to file.lastModified()
            delay(10_000)
        } while (before != file.length() to file.lastModified())
    }

    private suspend fun send(id: String, file: File) = turn.withLock {
        if (file.lastModified() == LONG_AGO) {
            file.parentFile?.deleteRecursively()
            return@withLock
        }
        // It may have moved or got another name meanwhile.
        val item = files.these(listOf(id)).firstOrNull()
        val folder = item?.folder ?: return@withLock
        val now = File(file.parentFile, item.name)
        if (now != file) file.renameTo(now)
        written[id] = now
        raff.uploads.addOwn(folder, now)
        here.contentResolver.notifyChange(inside(here, folder), null)
    }

    override fun openDocumentThumbnail(documentId: String, sizeHint: Point, signal: CancellationSignal?) =
        answer(signal) {
            val address = pictureOf(findEntry(documentId), raff.login) ?: throw FileNotFoundException(documentId)
            val loader = SingletonImageLoader.get(here)
            loader.execute(ImageRequest.Builder(here).data(address).build())
            val picture = loader.diskCache?.openSnapshot(address) ?: throw FileNotFoundException(documentId)
            picture.use {
                val file = ParcelFileDescriptor.open(it.data.toFile(), MODE_READ_ONLY)
                AssetFileDescriptor(file, 0, AssetFileDescriptor.UNKNOWN_LENGTH)
            }
        }

    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String = answer {
        if (mimeType == Document.MIME_TYPE_DIR) return@answer files.addFolder(parentDocumentId, displayName)
        val ending = MimeTypeMap.getSingleton().getExtensionFromMimeType(mimeType)
        val hasNone = split(displayName).second.isEmpty() && ending != null
        val name = if (hasNone) "$displayName.$ending" else displayName
        val new = Sending(raff.login.api, raff.source).begin(parentDocumentId, name)
        files.askNow()
        new.id ?: throw FileNotFoundException(new.problem)
    }

    /** Nothing means that it is still the same one. */
    override fun renameDocument(documentId: String, displayName: String): String? = answer {
        raff.actions.rename(findEntry(documentId), displayName)
        null
    }

    override fun moveDocument(
        sourceDocumentId: String,
        sourceParentDocumentId: String,
        targetParentDocumentId: String
    ): String = answer {
        raff.actions.moveNow(findEntry(sourceDocumentId), targetParentDocumentId)
        sourceDocumentId
    }

    override fun deleteDocument(documentId: String) {
        answer { raff.actions.removeNow(findEntry(documentId)) }
        revokeDocumentPermission(documentId)
    }

    /** Whoever may use a folder may use everything below it, and nothing else. */
    override fun isChildDocument(parentDocumentId: String, documentId: String) = answer {
        parentDocumentId in wayTo(documentId)
    }

    override fun findDocumentPath(parentDocumentId: String?, childDocumentId: String): Path = answer {
        val way = wayTo(childDocumentId)
        val rest = if (parentDocumentId == null) way else way.dropWhile { it != parentDocumentId }
        if (rest.isEmpty()) throw FileNotFoundException(childDocumentId)
        Path((if (way.first() == SHARED) SHARED else MINE).takeIf { parentDocumentId == null }, rest)
    }

    private suspend fun wayTo(id: String): List<String> {
        val way = files.wayTo(id).map { it.first }
        val isMine = way.firstOrNull() == raff.login.accountOnceKnown()?.folder
        return if (isMine || way.isEmpty()) way else listOf(SHARED) + way
    }

    companion object {
        private const val MINE = "mine"
        private val SHARED = Lists.Shared.id
        private const val FLAGS = Root.FLAG_SUPPORTS_SEARCH or Root.FLAG_SUPPORTS_RECENTS or
            Root.FLAG_SUPPORTS_IS_CHILD
        private const val CHANGES = Document.FLAG_SUPPORTS_RENAME or Document.FLAG_SUPPORTS_DELETE or
            Document.FLAG_SUPPORTS_MOVE
        private const val SMALL = 10_000_000L

        /** The Files app of the phone gives up after 20 seconds. */
        private const val PATIENCE = 12_000L

        /** A file with this date is one that nobody wrote into. */
        private const val LONG_AGO = 1_000_000_000_000L
        private val ROOT = arrayOf(
            Root.COLUMN_ROOT_ID,
            Root.COLUMN_DOCUMENT_ID,
            Root.COLUMN_TITLE,
            Root.COLUMN_SUMMARY,
            Root.COLUMN_ICON,
            Root.COLUMN_FLAGS,
            Root.COLUMN_AVAILABLE_BYTES
        )
        private val DOCUMENT = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
            Document.COLUMN_FLAGS
        )

        /** As long as nobody asked for anything, nobody has to hear what is new. */
        @Volatile private var wasAsked = false

        fun authority(context: Context) = "${context.packageName}.files"

        private fun tops(context: Context): Uri = DocumentsContract.buildRootsUri(authority(context))

        private fun inside(context: Context, folder: String): Uri =
            DocumentsContract.buildChildDocumentsUri(authority(context), folder)

        /** Tells the phone what is new, for as long as the app lives. */
        suspend fun follow(raff: Raff, context: Context) = coroutineScope {
            val resolver = context.contentResolver
            launch {
                combine(raff.login.who, raff.choices.now, raff.files.drives) { who, choices, drives ->
                    Triple(who, choices?.isLocked, drives)
                }.distinctUntilChanged().collect { resolver.notifyChange(tops(context), null) }
            }
            var before = emptyMap<String, Long>()
            raff.files.news.collect { now ->
                if (wasAsked) {
                    val new = now.filter { (id, count) -> before[id] != count }.keys
                    for (id in new) resolver.notifyChange(inside(context, id), null)
                    if (SHARED in new) resolver.notifyChange(tops(context), null)
                }
                before = now
            }
        }
    }
}
