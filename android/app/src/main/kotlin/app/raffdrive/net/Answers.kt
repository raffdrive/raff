package app.raffdrive.net

import android.util.LruCache
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.raffdrive.api.models.Access
import app.raffdrive.api.models.Activity
import app.raffdrive.api.models.Device
import app.raffdrive.api.models.NewsList
import app.raffdrive.api.models.PhotoAbout
import app.raffdrive.api.models.PublicLink
import app.raffdrive.api.models.StorageParts
import app.raffdrive.api.models.Table
import app.raffdrive.api.models.Trash
import app.raffdrive.api.models.Version
import app.raffdrive.api.models.ZipFolder
import app.raffdrive.files.LinkNow
import java.io.IOException

/** What the server said about something. The last answer stays until there is a new one. */
@Stable
class Answer<T : Any>(private val ask: suspend () -> T) {
    var now by mutableStateOf<T?>(null)
    var trouble by mutableStateOf<IOException?>(null)
        private set

    /** If somebody changes it while the server answers, that answer is already old, so it asks again. */
    suspend fun load() = try {
        do {
            val before = now
            val new = ask()
            val isOld = now !== before
            if (!isOld) now = new
        } while (isOld)
        trouble = null
    } catch (error: IOException) {
        trouble = error
    }
}

/** What only the server knows, and nobody needs without a network. */
class Answers(private val api: () -> Api) {
    private val known = LruCache<String, Answer<*>>(100)

    @Suppress("UNCHECKED_CAST")
    private fun <T : Any> of(key: String, ask: suspend () -> T): Answer<T> = synchronized(known) {
        known[key] as Answer<T>? ?: Answer(ask).also { known.put(key, it) }
    }

    /** The beginning of what is in the bin of a drive. */
    fun bin(drive: String) = of("bin of $drive") { binAfter(drive, null) }

    suspend fun binAfter(drive: String, after: String?): Trash =
        api().ask("GET", "drives/$drive/trash", null, "after" to after, "most" to "200")

    fun storage(drive: String) = of<StorageParts>("storage of $drive") { api().get("drives/$drive/storage") }

    /** Who may open it. */
    fun access(item: String) = of<List<Access>>("access to $item") { api().get("items/$item/access") }

    fun link(item: String) = of("link of $item") { LinkNow(api().get<PublicLink?>("items/$item/link")) }

    fun versions(file: String) = of<List<Version>>("versions of $file") { api().get("files/$file/versions") }

    /** What happened to it, the newest first. */
    fun activity(item: String) = of("activity of $item") { activityAfter(item, null) }

    suspend fun activityAfter(item: String, after: String?): Activity =
        api().ask("GET", "items/$item/activity", null, "after" to after, "most" to "50")

    /** What is in a zip, or in one folder of it. */
    fun inside(zip: String, folder: String) = of<ZipFolder>("$folder in $zip") {
        api().patient().ask("GET", "files/$zip/inside", null, "folder" to folder)
    }

    /** What the camera wrote into a photo. */
    fun photo(file: String, version: String?) =
        of<PhotoAbout>("photo $file $version") { api().get("files/$file/about") }

    /** One sheet of a table, as much of it as a phone has room for. */
    suspend fun table(file: String, version: String?, sheet: Int): Table = api().patient().ask(
        "GET",
        "files/$file/table",
        null,
        "version" to version,
        "sheet" to "$sheet",
        "short" to "true"
    )

    /** What somebody should hear about, the newest first. */
    fun news() = of("news") { newsAfter(null) }

    suspend fun newsAfter(after: String?): NewsList = api().ask("GET", "news", null, "after" to after, "most" to "50")

    /** Where this person is logged in. */
    fun devices() = of<List<Device>>("devices") { api().get("devices") }

    fun forgetAll() = known.evictAll()
}
