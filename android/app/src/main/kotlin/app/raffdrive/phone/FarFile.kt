package app.raffdrive.phone

import android.os.ProxyFileDescriptorCallback
import android.system.ErrnoException
import android.system.OsConstants.EIO
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.net.contentOf
import app.raffdrive.store.Entry
import java.io.EOFException
import java.io.IOException
import okhttp3.Response
import okio.BufferedSource

/**
 * A big file for another app. It comes from the server while the app reads it, so a film begins at
 * once and needs no room on this phone.
 */
class FarFile(private val api: Api, private val item: Entry, private val onEnd: () -> Unit) :
    ProxyFileDescriptorCallback() {
    private var answer: Response? = null

    /** How far the answer was read. */
    private var place = 0L

    override fun onGetSize() = item.bytes

    override fun onRead(offset: Long, size: Int, data: ByteArray): Int {
        val wanted = minOf(size.toLong(), item.bytes - offset).toInt()
        if (wanted <= 0) return 0
        repeat(TRIES) { turn ->
            try {
                read(offset, wanted, data)
                return wanted
            } catch (error: IOException) {
                close()
                if (error is Refused && error.isFinal) throw ErrnoException("read", EIO, error)
                Thread.sleep(500L * turn)
            }
        }
        throw ErrnoException("read", EIO)
    }

    private fun read(offset: Long, wanted: Int, data: ByteArray) {
        val source = from(offset)
        var here = 0
        while (here < wanted) {
            val count = source.read(data, here, wanted - here)
            if (count < 0) throw EOFException()
            here += count
        }
        place = offset + wanted
    }

    /** Most apps read one piece after the other, so one question is enough for all of them. */
    private fun from(offset: Long): BufferedSource {
        answer?.let {
            if (offset - place in 0..NEAR) return it.body.source().apply { skip(offset - place) }
        }
        close()
        val request = api.request(api.contentOf(item.id, item.version)).header("Range", "bytes=$offset-").build()
        val new = api.http.newCall(request).execute()
        answer = new
        if (new.code != 206) throw Refused(new.code, null)
        return new.body.source()
    }

    private fun close() {
        answer?.close()
        answer = null
    }

    override fun onRelease() {
        close()
        onEnd()
    }

    private companion object {
        const val TRIES = 4

        /** So many bytes come faster than the answer to a new question. */
        const val NEAR = 256 * 1024L
    }
}
