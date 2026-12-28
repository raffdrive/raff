package app.raffdrive.login

import app.raffdrive.api.models.Start
import app.raffdrive.net.API
import app.raffdrive.net.Api
import app.raffdrive.net.Refused
import app.raffdrive.net.ServerTooOld
import app.raffdrive.net.Strange
import java.io.IOException
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient

/** There is something at this address, but it is not Raff. Or it is no address at all. */
class NoRaff : IOException()

/** A Raff that answers. */
class Door(val address: HttpUrl, val start: Start) {
    val isOpenToAll get() = !address.isHttps
}

/**
 * Finds the server behind what somebody typed: `files.example.com`, or the whole address of a page
 * that they copied. Always with https first. Without it only at home, where nobody has a
 * certificate, or if they typed `http` themselves.
 */
suspend fun findDoor(http: OkHttpClient, typed: String): Door {
    val text = typed.trim()
    if (text.contains("://")) return knock(http, text.toHttpUrlOrNull() ?: throw NoRaff())
    val safe = "https://$text".toHttpUrlOrNull() ?: throw NoRaff()
    return try {
        knock(http, safe)
    } catch (error: IOException) {
        // "http://home:8080" and "https://home:443": without a port both have their own.
        val open = "http://$text".toHttpUrlOrNull()
        if (open == null || !isAtHome(safe.host)) throw error
        runCatching { knock(http, open) }.getOrElse { throw error }
    }
}

private suspend fun knock(http: OkHttpClient, url: HttpUrl): Door {
    val api = Api(url.newBuilder().encodedPath("/").query(null).fragment(null).build(), http)
    try {
        // It may send us on, for example from http to https. That is where Raff really is.
        return api.send(api.request(api.at("start")).build()) { answer ->
            val address = answer.request.url.newBuilder().encodedPath("/").query(null).build()
            val start: Start = Api.read(answer.body.string())
            if (start.api < API) throw ServerTooOld()
            Door(address, start)
        }
    } catch (error: IOException) {
        val isRefused = error is Refused && (error.isOther || (error.status in 400..499 && error.status != 426))
        throw if (error is Strange || isRefused) {
            NoRaff()
        } else {
            error
        }
    }
}

private val HOME_6 = Regex("::1|f[cd].*|fe[89ab].*")

/** The name of a computer in the same house, or an address that the internet does not know. */
fun isAtHome(host: String): Boolean {
    val parts = host.split('.').map { it.toIntOrNull() }
    if (parts.size == 4 && parts.all { it != null }) {
        val (one, two) = parts.filterNotNull()
        return when (one) {
            10, 127 -> true
            192 -> two == 168
            172 -> two in 16..31
            100 -> two in 64..127
            else -> false
        }
    }
    if (host.contains(':')) return HOME_6.matches(host)
    return !host.contains('.') ||
        listOf(".local", ".lan", ".home", ".internal", ".home.arpa").any(host::endsWith)
}
