package app.raffdrive.view

import android.content.Context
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
        val api = context.raff.login.api.patient(3)
        val address = api.at("files/${item.id}/pdf").newBuilder().addQueryParameter("version", item.version).build()
        api.bring(address, 0, { FileOutputStream(part) }) {}
        if (!part.renameTo(file)) throw IOException("no room for it")
    } catch (error: Refused) {
        throw if (error.status == 404) Broken() else error
    } finally {
        part.delete()
    }
    home.listFiles().orEmpty().sortedByDescending { it.lastModified() }.drop(MOST).forEach { it.delete() }
    file
}

fun forgetPages(context: Context) = context.pages.deleteRecursively()
