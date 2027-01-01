package app.raffdrive.view

import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.LoadParams
import android.graphics.pdf.PdfRenderer
import android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.ParcelFileDescriptor
import android.os.RemoteException
import android.util.LruCache
import androidx.core.graphics.createBitmap
import androidx.core.net.toUri
import java.io.IOException
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Draws PDFs in a process of its own. Its rules are Android's strictest: no files, no network, nothing
 * of this app. An evil PDF can break only this, and then the app says that it cannot be shown.
 */
class PdfService : Service() {
    private val open = ConcurrentHashMap<Uri, Reader>()

    // Every time that somebody opens one it has its own address, so it has its own reader.
    override fun onBind(intent: Intent) = Reader().also { open[intent.data!!] = it }

    override fun onUnbind(intent: Intent): Boolean {
        open.remove(intent.data!!)?.close()
        return false
    }

    class Reader : PdfPages.Stub() {
        private var pdf: PdfRenderer? = null

        @Synchronized override fun open(file: ParcelFileDescriptor, password: String?): Int = try {
            val reader = if (password != null && Build.VERSION.SDK_INT >= 35) {
                PdfRenderer(file, LoadParams.Builder().setPassword(password).build())
            } else {
                PdfRenderer(file)
            }
            reader.also { pdf = it }.pageCount
        } catch (_: SecurityException) {
            file.close()
            LOCKED
        } catch (_: Exception) {
            file.close()
            BROKEN
        }

        @Synchronized override fun height(page: Int): Float =
            pdf!!.openPage(page).use { it.height.toFloat() / it.width.coerceAtLeast(1) }.coerceIn(0.05f, 20f)

        @Synchronized override fun draw(page: Int, width: Int): Bitmap = pdf!!.openPage(page).use {
            val height = (width * (it.height.toFloat() / it.width.coerceAtLeast(1)).coerceIn(0.05f, 20f)).roundToInt()
            val paper = createBitmap(width, height.coerceIn(1, width * 4))
            paper.eraseColor(Color.WHITE)
            it.render(paper, null, null, RENDER_MODE_FOR_DISPLAY)
            paper
        }

        @Synchronized fun close() {
            pdf?.close()
            pdf = null
        }
    }

    companion object {
        const val LOCKED = -1
        const val BROKEN = -2
    }
}

/** This one wants a password, or another one. */
class Locked(val wasWrong: Boolean) : IOException()

class Broken : IOException()

/** A PDF that is open in the other process. */
class Pdf private constructor(private val context: Context, private val there: ServiceConnection) {
    private lateinit var pages: PdfPages
    var count = 0
        private set

    // One after the other: a page that somebody has scrolled past is not drawn at all.
    private val turns = Dispatchers.IO.limitedParallelism(1)
    private val drawn = object : LruCache<Pair<Int, Int>, Bitmap>(64_000) {
        override fun sizeOf(key: Pair<Int, Int>, value: Bitmap) = value.allocationByteCount / 1024
    }

    fun drawn(page: Int, width: Int): Bitmap? = drawn[page to width]

    /** Nothing if that page is broken. */
    suspend fun draw(page: Int, width: Int): Bitmap? = drawn[page to width]
        ?: ask { pages.draw(page, width) }?.also { drawn.put(page to width, it) }

    suspend fun height(page: Int): Float? = ask { pages.height(page) }

    private suspend fun <T> ask(question: () -> T): T? = withContext(turns) {
        try {
            question()
        } catch (_: RemoteException) {
            null
        } catch (_: RuntimeException) {
            null
        }
    }

    fun close() = context.unbindService(there)

    companion object {
        suspend fun open(context: Context, file: ParcelFileDescriptor, password: String?): Pdf {
            val answer = CompletableDeferred<PdfPages?>()
            val there = object : ServiceConnection {
                override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                    answer.complete(PdfPages.Stub.asInterface(binder))
                }

                override fun onServiceDisconnected(name: ComponentName) {
                    answer.complete(null)
                }
            }
            val intent = Intent(context, PdfService::class.java).setData("pdf:${UUID.randomUUID()}".toUri())
            context.bindService(intent, there, Context.BIND_AUTO_CREATE)
            val pdf = Pdf(context, there)
            var isOpen = false
            try {
                pdf.pages = withTimeoutOrNull(10_000) { answer.await() } ?: throw Broken()
                val count = withContext(Dispatchers.IO) { pdf.ask { pdf.pages.open(file, password) } }
                if (count == PdfService.LOCKED) throw Locked(password != null)
                if (count == null || count < 1) throw Broken()
                pdf.count = count
                isOpen = true
                return pdf
            } finally {
                file.close()
                if (!isOpen) pdf.close()
            }
        }
    }
}
