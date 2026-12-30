package app.raffdrive.phone

import android.database.Cursor
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Point
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.Server
import app.raffdrive.own
import app.raffdrive.picture
import app.raffdrive.raff
import app.raffdrive.store.Batch
import app.raffdrive.store.Step
import app.raffdrive.store.Upload
import java.io.FileNotFoundException
import kotlin.random.Random
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Before
import org.junit.Test

/** What other apps can do with our files, asked the way they ask it. Needs a real Raff. */
class FilesAppTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val resolver = context.contentResolver
    private val authority = FilesApp.authority(context)
    private val server = Server(context.raff)

    @Before fun start() = server.logIn()

    @After fun stop() {
        lock(false)
        server.clean()
    }

    private fun lock(isLocked: Boolean) = runBlocking {
        context.raff.choices.now.first { it != null }
        context.raff.choices.change { it.copy(isLocked = isLocked) }
        context.raff.choices.now.first { it?.isLocked == isLocked }
    }

    private fun uri(id: String) = DocumentsContract.buildDocumentUri(authority, id)

    private fun <T> all(uri: Uri, asked: Bundle = Bundle.EMPTY, read: (Cursor) -> T): List<T> =
        resolver.query(uri, null, asked, null)!!.use { row ->
            buildList { while (row.moveToNext()) add(read(row)) }
        }

    private fun children(folder: String) = DocumentsContract.buildChildDocumentsUri(authority, folder)

    private fun names(folder: String) =
        all(children(folder)) { it.text(Document.COLUMN_DISPLAY_NAME) }

    private fun Cursor.text(column: String) = getString(getColumnIndexOrThrow(column))

    private fun read(uri: Uri) = resolver.openInputStream(uri)!!.use { it.readBytes() }

    private fun soon(what: String, isTrue: () -> Boolean) {
        repeat(100) {
            if (isTrue()) return
            Thread.sleep(100)
        }
        error("not so: $what")
    }

    @Test fun listsWhatIsThere() {
        val folder = server.folder(own("App"))
        server.folder("Inside", folder)
        val red = server.file(folder, "red.jpg", picture(Color.RED))
        // Nobody opened this folder in the app yet.
        soon("the folder came") { runCatching { names(folder) == listOf("Inside", "red.jpg") }.getOrDefault(false) }

        val roots = DocumentsContract.buildRootsUri(authority)
        assertEquals(server.top(), all(roots) { it.text(Root.COLUMN_DOCUMENT_ID) }.first())
        lock(true)
        assertEquals(emptyList<String>(), all(roots) { it.text(Root.COLUMN_DOCUMENT_ID) })
        // Also for another app that still knows the file from before.
        assertThrows(FileNotFoundException::class.java) { read(uri(red)) }
        lock(false)

        assertEquals("image/jpeg", resolver.getType(uri(red)))
        lateinit var small: ByteArray
        soon("its small picture is made") {
            runCatching {
                // Whoever looks at the folder asks again, and hears that there is one now.
                names(folder)
                small = resolver.openTypedAssetFileDescriptor(
                    uri(red),
                    "image/*",
                    Bundle().apply {
                        putParcelable("android.content.extra.SIZE", Point(200, 200))
                    }
                )!!.use { it.createInputStream().readBytes() }
            }.isSuccess
        }
        assertNotNull(BitmapFactory.decodeByteArray(small, 0, small.size))

        val search = DocumentsContract.buildSearchDocumentsUri(authority, "mine", "red.jpg")
        val asked = Bundle().apply { putString("android:query-arg-display-name", "red.jpg") }
        val found = all(search, asked) { it.text(Document.COLUMN_DOCUMENT_ID) }
        assert(red in found)
        val tree = DocumentsContract.buildTreeDocumentUri(authority, server.top())
        val way = DocumentsContract.findDocumentPath(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, red))
        assertEquals(listOf(server.top(), folder, red), way!!.path)
    }

    @Test fun writesAndMoves() {
        val folder = server.folder(own("App"))
        soon("the folder came") { runCatching { names(folder) }.isSuccess }
        val note = DocumentsContract.createDocument(resolver, uri(folder), "text/plain", "note")!!
        assertEquals(listOf("note.txt"), names(folder))
        resolver.openOutputStream(note, "w")!!.use { it.write("Hello".toByteArray()) }
        // At once, whether it is on the server yet or not.
        soon("it is written") { String(read(note)) == "Hello" }
        resolver.openOutputStream(note, "wa")!!.use { it.write(" there".toByteArray()) }
        var there = ""
        val file = DocumentsContract.getDocumentId(note)
        soon("the server has it: $there") {
            there = runBlocking { runCatching { server.contentOf(file) }.getOrElse { "$it" } }
            there == "Hello there"
        }
        assertEquals("Hello there", String(read(note)))

        // Some apps save after every word. The last one counts.
        val words = List(30) { "word $it" }
        for (it in words) resolver.openOutputStream(note, "wt")!!.use { out -> out.write(it.toByteArray()) }
        soon("the last one is there") { runBlocking { server.contentOf(file) } == words.last() }
        soon("nothing waits") { context.raff.uploads.now.value.run { finished == all && failed == 0 } }
        assertEquals(words.last(), runBlocking { server.contentOf(file) })

        // Everything deleted and saved: it is empty now.
        resolver.openOutputStream(note, "wt")!!.close()
        soon("it is empty") { runBlocking { server.contentOf(file) }.isEmpty() }
        resolver.openOutputStream(note, "wt")!!.use { it.write(words.last().toByteArray()) }
        soon("it is full again") { runBlocking { server.contentOf(file) } == words.last() }

        DocumentsContract.renameDocument(resolver, note, "letter.txt")
        assertEquals(listOf("letter.txt"), names(folder))
        val deeper = DocumentsContract.createDocument(resolver, uri(folder), Document.MIME_TYPE_DIR, "Deeper")!!
        DocumentsContract.moveDocument(resolver, note, uri(folder), deeper)
        assertEquals(listOf("Deeper"), names(folder))
        assertEquals(listOf("letter.txt"), names(DocumentsContract.getDocumentId(deeper)))

        val tree = DocumentsContract.buildTreeDocumentUri(authority, folder)
        val id = DocumentsContract.getDocumentId(note)
        assertEquals(words.last(), String(read(DocumentsContract.buildDocumentUriUsingTree(tree, id))))
        // Whoever has only this folder gets nothing outside of it.
        assertThrows(SecurityException::class.java) {
            read(DocumentsContract.buildDocumentUriUsingTree(tree, server.top()))
        }
        DocumentsContract.deleteDocument(resolver, note)
        assertEquals(emptyList<String>(), names(DocumentsContract.getDocumentId(deeper)))
        assertThrows(FileNotFoundException::class.java) { read(note) }
    }

    /** The phone closed us while another app was still writing. */
    @Test fun whatWasWrittenGoesUpAfterARestart() {
        val folder = server.folder(own("App"))
        val id = server.file(folder, "note.txt", "old".toByteArray())
        soon("the folder came") { runCatching { names(folder) == listOf("note.txt") }.getOrDefault(false) }
        context.raff.source.place("note.txt", "own $id ").writeText("new")
        runBlocking { context.raff.written.goOn() }
        repeat(3) { if (runBlocking { server.contentOf(id) } != "new") Thread.sleep(5000) }
        soon("it is on the server") { runBlocking { server.contentOf(id) } == "new" }
        assertEquals(listOf("note.txt"), names(folder))
    }

    /** A whole folder goes up. Our own is as good as one of another app. */
    @Test fun aFolderIsReadToItsEnd() {
        val from = server.folder(own("App"))
        val deeper = server.folder("Deeper", from)
        server.file(from, "one.txt", "one".toByteArray())
        server.file(deeper, "two.txt", "two".toByteArray())
        server.folder("Empty", from)
        soon("the folder came") { runCatching { names(from).size == 3 && names(deeper).size == 1 }.getOrDefault(false) }
        val tree = DocumentsContract.buildTreeDocumentUri(authority, from)
        val uploads = context.raff.uploads

        fun isThere(to: String) = soon("all of it is there") {
            val top = names(to).singleOrNull()?.let {
                all(children(to)) { it.text(Document.COLUMN_DOCUMENT_ID) }.single()
            }
            top != null && names(top) == listOf("Deeper", "Empty", "one.txt")
        }
        val once = server.folder(own("App"))
        runBlocking { uploads.addTree(once, tree) }
        isThere(once)

        // The app was closed while it still looked through it.
        val again = server.folder(own("App"))
        runBlocking {
            context.raff.store.waiting().add(
                Upload(
                    batch = Batch.Mine,
                    uri = "$tree",
                    folder = again,
                    path = "",
                    isFolder = true,
                    step = Step.Reading
                )
            )
            uploads.wakeUp()
        }
        isThere(again)
        soon("nothing waits") { uploads.now.value.run { finished == all && failed == 0 } }
    }

    @Test fun readsBigOnesFromTheServer() {
        val folder = server.folder(own("App"))
        val bytes = Random(7).nextBytes(24_000_000)
        val film = server.file(folder, "film.mp4", bytes)
        soon("the folder came") { runCatching { names(folder) == listOf("film.mp4") }.getOrDefault(false) }
        resolver.openFileDescriptor(uri(film), "r")!!.use { file ->
            assertEquals(bytes.size.toLong(), file.statSize)
            val end = ByteArray(100_000)
            ParcelFileDescriptor.AutoCloseInputStream(file.dup()).channel.use { channel ->
                channel.position(bytes.size - 100_000L)
                val all = java.nio.ByteBuffer.wrap(end)
                do {
                    val count = channel.read(all)
                } while (all.hasRemaining() && count >= 0)
                assertArrayEquals(bytes.copyOfRange(bytes.size - 100_000, bytes.size), end)
                channel.position(0)
                assertArrayEquals(bytes, java.nio.channels.Channels.newInputStream(channel).readBytes())
            }
        }
    }
}
