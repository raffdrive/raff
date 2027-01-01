package app.raffdrive.net

import android.net.Uri
import app.raffdrive.api.models.ApiError
import app.raffdrive.api.models.Changes
import app.raffdrive.api.models.ComeIn
import app.raffdrive.api.models.DeviceKey
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Folder
import app.raffdrive.api.models.Found
import app.raffdrive.api.models.Start
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.coroutines.executeAsync

/** The server got the question and said no. */
class Refused(status: Int, why: String?) : IOException(why ?: "") {
    /**
     * With a reason it is Raff that says no. Without one it can be something in between, for example
     * a proxy while Raff starts again. It cannot know what is there and who may see it.
     */
    val status = if (why == null && status in setOf(401, 403, 404)) 502 else status

    /** Nothing at this address looks like Raff. */
    val isOther = why == null && status in 400..499

    /** Asking again would not change this answer. A newer app would, so with 426 everything waits for it. */
    val isFinal get() = (this.status < 500 || this.status == 507) && this.status !in setOf(408, 423, 425, 426, 429)
}

/** This phone may not ask any more. Whatever goes on in the background stops. */
class LoggedOut : Exception()

/** An answer that this app cannot read: no Raff, or a much newer one. */
class Strange(cause: Throwable) : IOException(cause)

val json = Json {
    ignoreUnknownKeys = true // a newer server may say more
    coerceInputValues = true
    explicitNulls = false
}

/** `language`: in which the server should say why something does not work. */
fun httpClient(name: String, fit: MutableStateFlow<Fit>, language: () -> String) = OkHttpClient.Builder()
    .connectTimeout(10, TimeUnit.SECONDS)
    .readTimeout(30, TimeUnit.SECONDS)
    .writeTimeout(30, TimeUnit.SECONDS)
    .addInterceptor { chain ->
        val request = chain.request().newBuilder().header("User-Agent", name).header("Accept-Language", language())
        chain.proceed(request.build())
    }
    .addInterceptor(watch(fit))
    .build()

/** What opens a locked file. In a header, because addresses are written into logs. */
fun Request.Builder.unlock(password: String?) = apply { password?.let { header("Raff-Password", Uri.encode(it)) } }

/** All questions to one server. With the key of this phone they are asked by the person who logged in. */
class Api(
    val address: HttpUrl,
    val http: OkHttpClient,
    private val key: String? = null,
    /** Before something important: is it still them? */
    val prove: suspend () -> Boolean = { false }
) {
    /** The same, for what takes the server a while. */
    fun patient(minutes: Long = 2) = Api(
        address,
        http.newBuilder().readTimeout(minutes, TimeUnit.MINUTES).writeTimeout(1, TimeUnit.MINUTES).build(),
        key,
        prove
    )

    suspend fun start(): Start = ask("GET", "start")

    /** Does it answer right now? */
    suspend fun isThere() = try {
        start()
        true
    } catch (error: IOException) {
        error is Refused && error.isFinal
    }

    suspend fun comeIn(code: String, secret: String): DeviceKey = ask("POST", "app/login", say(ComeIn(code, secret)))

    suspend fun logOut(): Unit = ask("POST", "logout")

    /** A part of a folder: what comes after this one, and so many at most. */
    suspend fun folder(id: String, after: String?, most: Int): Folder =
        ask("GET", "folders/$id", null, "after" to after, "most" to "$most")

    /** Without a place, the answer only says where to begin. */
    suspend fun changes(after: String?): Changes = ask("GET", "changes", null, "after" to after)

    /** `shared`, `starred`, `recent` or `links`. */
    suspend fun list(name: String): List<Found> = ask("GET", name)

    suspend fun drives(): List<Drive> = ask("GET", "drives")

    /** The address of something on the server, such as `files/{id}/picture`. */
    fun at(path: String): HttpUrl = address.newBuilder().addPathSegment("api").addPathSegments(path).build()

    fun request(url: HttpUrl): Request.Builder = sign(Request.Builder().url(url))

    /** With the key of this phone, and what this app understands. Only for questions to [address]. */
    fun sign(request: Request.Builder): Request.Builder =
        request.header(APP, "$API").apply { key?.let { header("Authorization", "Bearer $it") } }

    suspend inline fun <reified T> get(path: String): T = ask("GET", path)

    suspend inline fun <reified T, reified B> post(path: String, body: B): T = ask("POST", path, say(body))

    suspend inline fun <reified B> put(path: String, body: B): Unit = ask("PUT", path, say(body))

    suspend inline fun <reified T> delete(path: String): T = ask("DELETE", path)

    inline fun <reified T> say(it: T) = json.encodeToString(it).toRequestBody(JSON)

    suspend inline fun <reified T> ask(
        method: String,
        path: String,
        body: RequestBody? = null,
        vararg question: Pair<String, String?>,
        password: String? = null
    ): T {
        val sent = body ?: if (method == "GET") null else ByteArray(0).toRequestBody()
        val url = at(path).newBuilder()
        for ((name, value) in question) if (value != null) url.addQueryParameter(name, value)
        val request = request(url.build()).method(method, sent).unlock(password).build()
        val text = try {
            send(request) { it.body.string() }
        } catch (error: Refused) {
            if (error.status != 428 || !prove()) throw error
            send(request) { it.body.string() }
        }
        return if (T::class == Unit::class) Unit as T else read(text)
    }

    /** Sends it, and gives the answer to `read` if the server said yes. */
    suspend fun <T> send(request: Request, read: (Response) -> T): T = withContext(Dispatchers.IO) {
        http.newCall(request).executeAsync().use { answer ->
            if (!answer.isSuccessful) throw Refused(answer.code, whyNot(answer))
            read(answer)
        }
    }

    private fun whyNot(answer: Response) =
        runCatching { json.decodeFromString<ApiError>(answer.body.string()).message }.getOrNull()

    companion object {
        val JSON = "application/json".toMediaType()

        inline fun <reified T> read(text: String): T = try {
            json.decodeFromString(text)
        } catch (error: SerializationException) {
            throw Strange(error)
        }
    }
}
