package app.raffdrive.net

import java.io.IOException
import java.io.OutputStream
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import okhttp3.HttpUrl

/** This phone is full. */
class NoRoom(cause: Throwable? = null) : IOException(cause)

/** The address of what is in a version of a file. */
fun Api.contentOf(file: String, version: String?): HttpUrl =
    at("files/$file/content").newBuilder().addQueryParameter("version", version).build()

/**
 * Brings a file to this phone, or the rest of it if so many bytes are here already. `open` hears
 * whether it is only the rest, and `tell` how many bytes are here.
 */
suspend fun Api.bring(
    address: HttpUrl,
    here: Long,
    open: (isRest: Boolean) -> OutputStream,
    password: String? = null,
    tell: (Long) -> Unit
) {
    val asked = currentCoroutineContext()
    val request = request(address).unlock(password)
    if (here > 0) request.header("Range", "bytes=$here-")
    send(request.build()) { answer ->
        val isRest = answer.code == 206
        var bytes = if (isRest) here else 0
        tell(bytes)
        open(isRest).use { out ->
            val piece = ByteArray(64 * 1024)
            val body = answer.body.byteStream()
            while (true) {
                asked.ensureActive()
                val count = body.read(piece)
                if (count < 0) break
                try {
                    out.write(piece, 0, count)
                } catch (error: IOException) {
                    throw NoRoom(error)
                }
                bytes += count
                tell(bytes)
            }
        }
    }
}
