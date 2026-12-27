package app.raffdrive.uploads

import android.util.Base64
import app.raffdrive.api.models.Compared
import app.raffdrive.api.models.NewFile
import app.raffdrive.api.models.OnDevice
import app.raffdrive.api.models.Outcome
import app.raffdrive.api.models.Progress
import app.raffdrive.net.json
import java.util.concurrent.CopyOnWriteArrayList
import java.util.zip.CRC32
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import okhttp3.MultipartReader
import okio.Buffer
import okio.ByteString

/** Only what is needed to say whether it is the same file: films are too big for the memory of a phone. */
data class Saved(val path: String, val bytes: Long, val sum: Long)

fun sumOf(bytes: ByteString) = CRC32().apply { update(bytes.asByteBuffer()) }

/** Saves what arrives, and breaks when it is told to. */
class FakeUploads : Dispatcher() {
    val saved = CopyOnWriteArrayList<Saved>()
    val asked = CopyOnWriteArrayList<String>()
    private class Begun(val path: String, val all: Long, var here: Long = 0, val sum: CRC32 = CRC32())

    private val begun = HashMap<String, Begun>()
    var problem: (path: String) -> MockResponse? = { null }

    @Synchronized override fun dispatch(request: RecordedRequest): MockResponse {
        val path = request.url.encodedPath.removePrefix("/api/")
        asked += "${request.method} $path"
        problem(path)?.let { return it }
        return when {
            path.endsWith("/compare") -> compare(json.decodeFromString(request.body!!.utf8()))

            path.endsWith("/files") -> bundle(request)

            path.endsWith("/uploads") -> begin(request)

            request.method == "PATCH" -> piece(path.substringAfter('/'), request)

            else -> begun[path.substringAfter('/')]?.let { say(Progress(it.here, it.all, null)) }
                ?: MockResponse(code = 404, body = """{"message":"Not there."}""")
        }
    }

    private fun compare(some: List<OnDevice>): MockResponse {
        fun which(isRight: (OnDevice, Long) -> Boolean) = some.indices.filter { at ->
            saved.any { it.path == some[at].path && isRight(some[at], it.bytes) }
        }.map(Int::toLong)
        return say(Compared(which { it, bytes -> it.bytes == bytes }, which { it, bytes -> it.bytes != bytes }))
    }

    private fun bundle(request: RecordedRequest): MockResponse {
        val kind = request.headers["Content-Type"]!!.substringAfter("boundary=")
        val parts = MultipartReader(Buffer().write(request.body!!), kind)
        val list: List<NewFile> = json.decodeFromString(parts.nextPart()!!.body.readUtf8())
        return say(
            list.map {
                val bytes = parts.nextPart()!!.body.readByteString()
                saved += Saved(it.path, bytes.size.toLong(), sumOf(bytes).value)
                Outcome(null, it.path, null)
            }
        )
    }

    private fun begin(request: RecordedRequest): MockResponse {
        val about = request.headers["Upload-Metadata"]!!.split(",").associate {
            it.substringBefore(' ') to String(Base64.decode(it.substringAfter(' '), Base64.DEFAULT))
        }
        val id = "u${begun.size}"
        begun[id] = Begun(about["path"]!!, request.headers["Upload-Length"]!!.toLong())
        return MockResponse.Builder().code(201).addHeader("Location", "/api/uploads/$id").build()
    }

    private fun piece(id: String, request: RecordedRequest): MockResponse {
        val it = begun[id]!!
        val body = request.body!!
        if (request.headers["Upload-Offset"]!!.toLong() != it.here) return MockResponse(code = 409)
        it.sum.update(body.asByteBuffer())
        it.here += body.size
        if (it.here == it.all) saved += Saved(it.path, it.all, it.sum.value)
        return MockResponse.Builder().code(204).addHeader("Upload-Offset", "${it.here}").build()
    }

    private inline fun <reified T> say(it: T) = MockResponse(body = json.encodeToString(it))
}
