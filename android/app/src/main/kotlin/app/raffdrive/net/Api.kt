package app.raffdrive.net

import app.raffdrive.api.models.ApiError
import app.raffdrive.api.models.ComeIn
import app.raffdrive.api.models.DeviceKey
import app.raffdrive.api.models.Start
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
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
class Refused(val status: Int, message: String) : IOException(message)

/** An answer that this app cannot read: no Raff, or a much newer one. */
class Strange(cause: Throwable) : IOException(cause)

val json = Json {
    ignoreUnknownKeys = true // a newer server may say more
    coerceInputValues = true
    explicitNulls = false
}

fun httpClient(name: String) = OkHttpClient.Builder()
    .connectTimeout(10, TimeUnit.SECONDS)
    .readTimeout(30, TimeUnit.SECONDS)
    .writeTimeout(30, TimeUnit.SECONDS)
    .addInterceptor { chain -> chain.proceed(chain.request().newBuilder().header("User-Agent", name).build()) }
    .build()

/** All questions to one server. With the key of this phone they are asked by the person who logged in. */
class Api(val address: HttpUrl, val http: OkHttpClient, private val key: String? = null) {
    suspend fun start(): Start = ask("GET", "start")

    suspend fun comeIn(code: String, secret: String): DeviceKey = ask("POST", "app/login", say(ComeIn(code, secret)))

    suspend fun logOut(): Unit = ask("POST", "logout")

    /** The address of something on the server, such as `files/{id}/picture`. */
    fun at(path: String): HttpUrl = address.newBuilder().addPathSegment("api").addPathSegments(path).build()

    fun request(url: HttpUrl): Request.Builder =
        Request.Builder().url(url).apply { key?.let { header("Authorization", "Bearer $it") } }

    private inline fun <reified T> say(it: T) = json.encodeToString(it).toRequestBody(JSON)

    private suspend inline fun <reified T> ask(method: String, path: String, body: RequestBody? = null): T {
        val sent = body ?: if (method == "GET") null else ByteArray(0).toRequestBody()
        val text = send(request(at(path)).method(method, sent).build()) { it.body.string() }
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
        runCatching { json.decodeFromString<ApiError>(answer.body.string()).message }.getOrDefault("")

    companion object {
        val JSON = "application/json".toMediaType()

        inline fun <reified T> read(text: String): T = try {
            json.decodeFromString(text)
        } catch (error: SerializationException) {
            throw Strange(error)
        }
    }
}
