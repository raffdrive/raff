package app.raffdrive.uploads

import android.util.Base64
import androidx.core.net.toUri
import app.raffdrive.api.models.Compared
import app.raffdrive.api.models.IfExists
import app.raffdrive.api.models.NewFile
import app.raffdrive.api.models.OnDevice
import app.raffdrive.api.models.Outcome
import app.raffdrive.api.models.Progress
import app.raffdrive.api.models.Tree
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.net.json
import app.raffdrive.store.Upload
import java.io.IOException
import java.io.InputStream
import java.time.Instant
import java.util.concurrent.TimeUnit
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okio.BufferedSink

/** A part of a file, read while it goes. `onSent` hears about every piece. */
private class Bytes(
    private val source: Source,
    private val upload: Upload,
    private val from: Long,
    private val count: Long,
    private val onSent: (Long) -> Unit
) : RequestBody() {
    override fun contentType() = KIND
    override fun contentLength() = count

    /** Trying again is not done in secret: then the numbers would be wrong. */
    override fun isOneShot() = true

    override fun writeTo(sink: BufferedSink) {
        source.open(upload.id, upload.uri.toUri(), from).use { stream ->
            val buffer = ByteArray(64 * 1024)
            var left = count
            while (left > 0) {
                val read = try {
                    stream.read(buffer, 0, minOf(left, buffer.size.toLong()).toInt())
                } catch (error: IOException) {
                    throw Unreadable(upload.id, error)
                }
                if (read < 0) throw Unreadable(upload.id)
                sink.write(buffer, 0, read)
                left -= read
                onSent(read.toLong())
            }
            // It got longer since we looked. The first part alone would be a broken file.
            if (from + count == upload.bytes && hasMore(stream)) throw Unreadable(upload.id)
        }
    }
}

private fun hasMore(stream: InputStream) = runCatching { stream.read() >= 0 }.getOrDefault(false)

private val KIND = "application/offset+octet-stream".toMediaType()

/** The server confirms so much of a big one at once. More does not go through every proxy. */
const val PIECE = 64L * 1024 * 1024

private fun date(millis: Long?) = millis?.let { "${Instant.ofEpochMilli(it)}" }

/** The questions for uploads. A disk that turns can take a while until everything is saved. */
class Sending(api: Api, private val source: Source, private val piece: Long = PIECE) {
    private val api = Api(api, patient(api.http))

    suspend fun compare(folder: String, some: List<Upload>): Compared =
        api.post("folders/$folder/compare", some.map { OnDevice(it.bytes, it.path, date(it.changedAt)) })

    suspend fun addTree(folder: String, paths: List<String>): Tree = api.post("folders/$folder/tree", paths)

    /** Small files together. The answer says for each one whether it is saved. */
    suspend fun bundle(some: List<Upload>, onSent: (Long) -> Unit): List<Outcome> {
        val list = some.map { NewFile(it.path, date(it.changedAt), it.ifExists) }
        val body = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("files", json.encodeToString(list))
        for (it in some) body.addFormDataPart("file", "file", Bytes(source, it, 0, it.bytes, onSent))
        val request = api.request(api.at("folders/${some.first().folder}/files")).post(body.build()).build()
        return Api.read(api.send(request) { it.body.string() })
    }

    /** A new file with nothing in it yet, and maybe another name if there is one with this name. */
    suspend fun begin(folder: String, name: String): Outcome {
        val body = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("files", json.encodeToString(listOf(NewFile(name, ifExists = IfExists.keepBoth))))
            .addFormDataPart("file", "file", ByteArray(0).toRequestBody(KIND)).build()
        return api.ask<List<Outcome>>("POST", "folders/$folder/files", body).single()
    }

    /**
     * A big one goes in pieces, with the open protocol tus 1.0.0. The server keeps what it has, so it
     * goes on after a break, tomorrow too. `onSaved` hears where that is, and how much is there.
     */
    suspend fun big(upload: Upload, onSaved: suspend (address: String, arrived: Long) -> Unit, onSent: (Long) -> Unit) {
        var (address, arrived) = whereIsIt(upload) ?: (begin(upload) to 0L)
        onSaved(address, arrived)
        while (arrived < upload.bytes) {
            // The pieces before and after a break must be of the same file.
            val now = source.look(upload.uri.toUri())
            if (now == null || !source.isSame(upload, now)) throw Unreadable(upload.id)
            val count = minOf(piece, upload.bytes - arrived)
            val request = api.request(api.at("uploads/$address")).header("Tus-Resumable", "1.0.0")
                .header("Upload-Offset", "$arrived").patch(Bytes(source, upload, arrived, count, onSent)).build()
            arrived = api.send(request) { it.header("Upload-Offset")?.toLong() } ?: (arrived + count)
            onSaved(address, arrived)
        }
    }

    /** How much of it is there from the last time. Nothing if the server forgot it. */
    private suspend fun whereIsIt(upload: Upload): Pair<String, Long>? {
        val address = upload.address ?: return null
        return try {
            address to api.get<Progress>("uploads/$address").bytesHere
        } catch (error: Refused) {
            if (error.status == 404 || error.status == 410) null else throw error
        }
    }

    private suspend fun begin(upload: Upload): String {
        val about = listOfNotNull(
            "path" to upload.path,
            "ifExists" to upload.ifExists.value,
            date(upload.changedAt)?.let { "changedAt" to it }
        ).joinToString(",") { (name, value) -> "$name ${Base64.encodeToString(value.toByteArray(), Base64.NO_WRAP)}" }
        val request = api.request(api.at("folders/${upload.folder}/uploads")).header("Tus-Resumable", "1.0.0")
            .header("Upload-Length", "${upload.bytes}").header("Upload-Metadata", about)
            .post(ByteArray(0).toRequestBody(KIND)).build()
        val place = api.send(request) { it.header("Location") } ?: throw IOException("no address")
        return place.trimEnd('/').substringAfterLast('/')
    }

    /** Nobody wants it any more. Without an answer the server forgets it by itself, after a week. */
    suspend fun forget(address: String): Unit = api.delete("uploads/$address")

    private companion object {
        fun patient(http: OkHttpClient) =
            http.newBuilder().readTimeout(2, TimeUnit.MINUTES).writeTimeout(1, TimeUnit.MINUTES).build()
    }
}
