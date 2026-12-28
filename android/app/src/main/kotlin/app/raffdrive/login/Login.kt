package app.raffdrive.login

import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.Settings.Global
import android.util.Base64
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.core.net.toUri
import app.raffdrive.api.models.ComeIn
import app.raffdrive.api.models.Me
import app.raffdrive.net.API
import app.raffdrive.net.Api
import app.raffdrive.net.Fit
import app.raffdrive.net.json
import app.raffdrive.store.Setting
import app.raffdrive.store.Settings
import java.io.IOException
import java.security.MessageDigest
import java.security.SecureRandom
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.serialization.Serializable
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient

/** Who is logged in, and where. */
@Serializable
data class Account(
    val address: String,
    /** The key of this phone, locked by [Safe]. Nothing after the server logged this phone out. */
    val key: String?,
    val id: String,
    val name: String,
    val email: String,
    /** The top folder of their own drive. */
    val folder: String,
    val scansFiles: Boolean = false,
    val isAdmin: Boolean = false
)

/** For all screens that somebody only sees after a login. */
val LocalAccount = staticCompositionLocalOf<Account> { error("nobody is logged in") }

sealed interface Who {
    /** The phone did not say it yet. That takes a few milliseconds. */
    data object Unknown : Who
    data object Nobody : Who
    data class Somebody(val account: Account, val api: Api) : Who

    /** They were logged in until the server said no. What this phone knows and still has to send stays. */
    data class LoggedOut(val account: Account) : Who
}

class NotLoggedIn : IOException()

/** What we remember while somebody is in the browser. The phone may close the app in the meantime. */
@Serializable
private data class Trip(
    val address: String,
    val secret: String,
    /** Whoever is logged in here only shows again that it is them. */
    val proves: String? = null
)

/** The name that somebody gave their phone, or the one it is sold with: "Galaxy S24 FE". */
fun phoneName(context: Context): String {
    Global.getString(context.contentResolver, Global.DEVICE_NAME)?.ifBlank { null }?.let { return it }
    val maker = Build.MANUFACTURER.replaceFirstChar(Char::uppercase)
    return if (Build.MODEL.startsWith(maker, ignoreCase = true)) Build.MODEL else "$maker ${Build.MODEL}"
}

/**
 * Logging in, once per phone. It happens in the browser, on our own website, so every way to log in
 * works there: SSO, passkeys, passwords. See `server/api/src/apps.rs` for the other half.
 */
class Login(
    private val settings: Settings,
    private val http: OkHttpClient,
    private val safe: Safe,
    life: CoroutineScope,
    /** What the list of devices calls it. */
    private val phone: String,
    private val fit: MutableStateFlow<Fit>,
    /** Everything that this phone knows from the server goes. */
    private val forgetAll: suspend () -> Unit
) {
    val proof = Proof()

    /** To ask as the person who is logged in. Nobody else can. */
    val api get() = (who.value as? Who.Somebody)?.api ?: throw NotLoggedIn()

    /** The same for work that begins together with the app. */
    suspend fun accountOnceKnown() = (who.first { it != Who.Unknown } as? Who.Somebody)?.account

    suspend fun apiOnceKnown(): Api = who.first { it != Who.Unknown }.let { api }

    val who: StateFlow<Who> = settings.follow(ACCOUNT).distinctUntilChanged()
        .map { known ->
            val account = known?.let { json.decodeFromString<Account>(it) }
            when {
                account == null -> Who.Nobody

                account.key == null -> Who.LoggedOut(account)

                else -> safe.open(account.key)?.let {
                    Who.Somebody(account, Api(account.address.toHttpUrl(), http, it, proof::ask))
                }
                    ?: Who.LoggedOut(account)
            }
        }
        .stateIn(life, SharingStarted.Eagerly, Who.Unknown)

    suspend fun find(typed: String) = findDoor(http, typed)

    /** The page to open in the browser. */
    suspend fun leave(door: Door): Uri = leave(Trip(door.address.toString(), newSecret()))

    /** The page that asks who somebody is who is logged in here. */
    suspend fun leaveToProve(): Uri = leave(Trip(api.address.toString(), newSecret(), proves = accountOnceKnown()?.id))

    private suspend fun leave(trip: Trip): Uri {
        settings.set(Setting(TRIP, json.encodeToString(trip)))
        val asked = MessageDigest.getInstance("SHA-256").digest(trip.secret.toByteArray())
        val page = trip.address.toUri().buildUpon().appendPath("app")
            .appendQueryParameter("secret", Base64.encodeToString(asked, TEXT))
            .appendQueryParameter("phone", phone)
        trip.proves?.let { page.appendQueryParameter("prove", it) }
        return page.build()
    }

    private fun newSecret() = Base64.encodeToString(ByteArray(32).also(SecureRandom()::nextBytes), TEXT)

    /** Back from the browser with a code. False if nobody here asked for it. */
    suspend fun comeBack(from: Uri): Boolean {
        val code = from.getQueryParameter("code") ?: return false
        val trip = settings.get(TRIP)?.let { json.decodeFromString<Trip>(it) } ?: return false
        if (trip.proves != null) {
            // Android may have closed the app in the meantime. Then it first has to find its key again.
            apiOnceKnown().post<Unit, ComeIn>("app/proved", ComeIn(code, trip.secret))
            settings.forget(TRIP)
            proof.answer(true)
            return true
        }
        val address = trip.address.toHttpUrl()
        val key = Api(address, http).comeIn(code, trip.secret).key
        settings.forget(TRIP)
        val start = Api(address, http, key).start()
        remember(trip.address, key, checkNotNull(start.me), start.scansFiles)
        return true
    }

    private suspend fun remember(address: String, key: String, me: Me, scansFiles: Boolean) {
        val account = Account(address, safe.lock(key), me.id, me.name, me.email, me.folder, scansFiles, me.isAdmin)
        val before = settings.get(ACCOUNT)?.let { json.decodeFromString<Account>(it) }
        if (before?.address != address || before.id != me.id) forgetAll()
        settings.set(Setting(ACCOUNT, json.encodeToString(account)))
    }

    /** Their name and what they may do can change while they are logged in. */
    suspend fun lookAgain() {
        val somebody = who.value as? Who.Somebody ?: return
        val start = somebody.api.start()
        // Whoever logged out while the server answered stays logged out.
        if ((who.value as? Who.Somebody)?.account != somebody.account) return
        fit.value = if (start.api < API) Fit.ServerTooOld else Fit.Fine
        val me = start.me ?: return
        val now = somebody.account.copy(
            name = me.name,
            email = me.email,
            scansFiles = start.scansFiles,
            isAdmin = me.isAdmin
        )
        if (now != somebody.account) settings.set(Setting(ACCOUNT, json.encodeToString(now)))
    }

    /** The server does not know this phone any more. */
    suspend fun wasLoggedOut() {
        val somebody = who.value as? Who.Somebody ?: return
        settings.set(Setting(ACCOUNT, json.encodeToString(somebody.account.copy(key = null))))
    }

    /** Works without a network too: then the key is gone here, and the website still lists the phone. */
    suspend fun logOut() {
        val somebody = who.value as? Who.Somebody
        settings.forget(ACCOUNT)
        forgetAll()
        runCatching { somebody?.api?.logOut() }
    }

    private companion object {
        const val ACCOUNT = "account"
        const val TRIP = "trip"
        const val TEXT = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP
    }
}
