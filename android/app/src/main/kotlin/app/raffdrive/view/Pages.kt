package app.raffdrive.view

import android.content.Context
import android.os.ParcelFileDescriptor
import app.raffdrive.net.Refused
import app.raffdrive.net.bring
import app.raffdrive.raff
import app.raffdrive.store.Entry
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** So many documents stay on this phone, those that somebody looked at last. */
private const val MOST = 20

private val Context.pages get() = cacheDir.resolve("pages")

/** A letter or slides as a PDF. The server makes it, and the first time that can take a while. */
suspend fun pagesOf(context: Context, item: Entry): File = withContext(Dispatchers.IO) {
    val home = context.pages.apply { mkdirs() }
    val file = home.resolve("${item.id} ${item.version}.pdf")
    if (file.isFile) return@withContext file.apply { setLastModified(System.currentTimeMillis()) }
    val part = File.createTempFile("coming", null, home)
    try {
        make(context, item, null) { FileOutputStream(part) }
        if (!part.renameTo(file)) throw IOException("no room for it")
    } finally {
        part.delete()
    }
    home.listFiles().orEmpty().sortedByDescending { it.lastModified() }.drop(MOST).forEach { it.delete() }
    file
}

/** The same for one with a password. It has no name on this phone, so nothing of it stays when nobody reads it any more. */
suspend fun unlockedPagesOf(context: Context, item: Entry, password: String): ParcelFileDescriptor =
    withContext(Dispatchers.IO) {
        val file = File.createTempFile("locked", null, context.cacheDir)
        val pages = try {
            ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_WRITE)
        } finally {
            file.delete()
        }
        try {
            make(context, item, password) { FileOutputStream(pages.fileDescriptor) }
        } catch (error: Throwable) {
            pages.close()
            throw error
        }
        pages
    }

private suspend fun make(context: Context, item: Entry, password: String?, open: () -> FileOutputStream) {
    val api = context.raff.login.api.patient(3)
    val address = api.at("files/${item.id}/pdf").newBuilder().addQueryParameter("version", item.version).build()
    try {
        api.bring(address, 0, { open() }, password) {}
    } catch (error: Refused) {
        throw error.of(password)
    }
}

/** Why the server could make nothing of it. */
fun Refused.of(password: String?): IOException = when (status) {
    404 -> Broken()
    423 -> Locked(password != null)
    else -> this
}

fun forgetPages(context: Context) = context.pages.deleteRecursively()
