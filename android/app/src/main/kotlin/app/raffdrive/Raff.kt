package app.raffdrive

import android.content.Context
import android.content.res.Resources
import android.database.SQLException
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.util.Log
import app.raffdrive.downloads.BringWork
import app.raffdrive.downloads.Downloads
import app.raffdrive.downloads.KeepWork
import app.raffdrive.downloads.Kept
import app.raffdrive.downloads.Outside
import app.raffdrive.downloads.makeRoom
import app.raffdrive.files.Actions
import app.raffdrive.files.Asked
import app.raffdrive.files.Copies
import app.raffdrive.files.Files
import app.raffdrive.files.Handing
import app.raffdrive.files.Search
import app.raffdrive.files.Searches
import app.raffdrive.files.pictureLoader
import app.raffdrive.files.pictureOf
import app.raffdrive.files.signed
import app.raffdrive.going.LaterWork
import app.raffdrive.login.Login
import app.raffdrive.login.NotLoggedIn
import app.raffdrive.login.Safe
import app.raffdrive.login.Who
import app.raffdrive.login.phoneName
import app.raffdrive.net.Answers
import app.raffdrive.net.Fit
import app.raffdrive.net.httpClient
import app.raffdrive.news.Push
import app.raffdrive.phone.FilesApp
import app.raffdrive.phone.Written
import app.raffdrive.photos.AutoUpload
import app.raffdrive.photos.Placing
import app.raffdrive.settings.Lock
import app.raffdrive.store.Batch
import app.raffdrive.store.Entry
import app.raffdrive.store.openStore
import app.raffdrive.ui.ChoiceStore
import app.raffdrive.ui.Notices
import app.raffdrive.ui.explain
import app.raffdrive.uploads.SendWork
import app.raffdrive.uploads.Source
import app.raffdrive.uploads.Uploads
import app.raffdrive.view.Viewing
import app.raffdrive.view.forgetPages
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/** Everything that lives as long as the app. Made once, and handed to whoever needs a part of it. */
class Raff(private val context: Context) {
    /** For what goes on while somebody looks at another screen. One thing that breaks stops no other. */
    val life = CoroutineScope(SupervisorJob() + Dispatchers.Default + CoroutineExceptionHandler { _, it -> broke(it) })
    val store = openStore(context)
    val choices = ChoiceStore(store.settings(), life)

    /** Whether this app and the server still understand each other. */
    val fit = MutableStateFlow(Fit.Fine)
    val http = httpClient("Raff/${BuildConfig.VERSION_NAME} (Android ${Build.VERSION.RELEASE}; ${Build.MODEL})", fit) {
        context.getString(R.string.language)
    }
    val login: Login = Login(store.settings(), http, Safe(), life, phoneName(context), fit, ::forgetAll)
    val files = Files(store, life, { login.api }, login::wasLoggedOut)
    val copies =
        Copies(context.cacheDir.resolve("copies"), context.filesDir.resolve("kept"), {
            login.api
        }, makeRoom = context::makeRoom)
    val search = Search(store.entries(), { login.api }, files::keep)

    val searches = Searches(store.settings(), life) { login.api }
    val answers = Answers { login.api }
    val resources: Resources get() = context.resources

    val notices = Notices()
    val lock = Lock(context)
    private val outside = Outside(context)
    val downloads = Downloads(
        store, files, copies, outside, life, login::apiOnceKnown, { context.resources.explain(it) },
        login::wasLoggedOut, ::showOffline
    ) { BringWork.enqueue(context) }
    val kept = Kept(store, files, copies, downloads, ::isCheap) { KeepWork.turn(context, it) }
    val actions = Actions(context, files, life, { login.api }, notices, outside, downloads)
    val handing = Handing(context, copies, life, notices)
    val source = Source(context)
    val uploads = uploads(Batch.Mine) { SendWork.enqueue(context, Batch.Mine) }
    val photos: AutoUpload = AutoUpload(
        context,
        store,
        life,
        uploads(Batch.Photos) { SendWork.enqueue(context, Batch.Photos, wantsWifi(), it) },
        account = login::accountOnceKnown
    )

    val push = Push(context, store.settings(), login, life)

    /** Nobody expected this. Mostly there is no room left on the phone, and then somebody can do something. */
    fun broke(error: Throwable) {
        Log.e("Raff", "something broke", error)
        if (error is SQLException) notices.tell(resources.getString(R.string.phone_full))
    }

    val written = Written(files, login, store, source, uploads, life) { FilesApp.tellNew(context, it) }

    private fun isCheap() = !context.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

    private fun wantsWifi() = photos.choice.value?.onlyWifi != false

    private fun uploads(batch: Batch, stayAwake: (Boolean) -> Unit): Uploads = Uploads(
        batch, store, source, life, login::apiOnceKnown, { context.resources.explain(it) },
        { runCatching { files.askNow() } }, login::wasLoggedOut, stayAwake,
        onNoFolder = { if (batch == Batch.Photos) photos.lostFolder(it) }
    )

    /** For pictures and films, which have their own ways to load. */
    val asMe = signed(http, login)

    /** The files that somebody goes through in the viewer, if it is open. */
    val viewing = MutableStateFlow<Viewing?>(null)

    /** The one of them that they see. */
    val open = MutableStateFlow<String?>(null)

    /** What somebody wants to do with a file, or with several. */
    val asked = MutableStateFlow<Asked?>(null)

    /** Somebody wants to know how far the photos are. */
    val showsPhotos = MutableStateFlow(false)

    /** What begins once somebody said where their photos go. */
    val placing = MutableStateFlow<Placing?>(null)

    /** What came from another app with Share, until somebody says where it goes. */
    val shared = MutableStateFlow(emptyList<Uri>())

    /** Somebody looks at the app right now. */
    @Volatile var isSeen = false

    init {
        SingletonImageLoader.setSafe { pictureLoader(it, asMe) }
        life.launch { FilesApp.follow(this@Raff, context) }
        life.launch { push.follow() }
        life.launch {
            login.who.collectLatest {
                if (it !is Who.Somebody) return@collectLatest
                wakeUp()
                kept.follow()
            }
        }
    }

    /** Its small picture is for the lists. */
    private fun showOffline(item: Entry) {
        val address = pictureOf(item, login) ?: return
        SingletonImageLoader.get(context).enqueue(ImageRequest.Builder(context).data(address).build())
    }

    private suspend fun wakeUp() {
        uploads.wakeUp()
        written.goOn()
        photos.uploads.wakeUp()
        downloads.wakeUp()
        photos.wakeUp()
    }

    /** Nobody is there to ask if nobody is logged in. Then the work itself says so. */
    suspend fun isThere() = try {
        login.apiOnceKnown().isThere()
    } catch (_: NotLoggedIn) {
        true
    }

    /** Whatever waits goes on right now. */
    suspend fun goAgain() {
        uploads.goAgain()
        photos.uploads.goAgain()
        downloads.goAgain()
    }

    /** The server is away and nobody looks. The phone may sleep, and asks again after a while. */
    suspend fun rest() {
        uploads.rest()
        photos.uploads.rest()
        downloads.rest()
        LaterWork.enqueue(context)
    }

    private suspend fun forgetAll() {
        push.forgetAll()
        uploads.cancel()
        written.forgetAll()
        photos.forgetAll()
        downloads.clear()
        kept.forgetAll()
        handing.stop()
        files.forgetAll()
        search.forgetAll()
        searches.forgetAll()
        copies.forgetAll()
        forgetPages(context)
        answers.forgetAll()
        viewing.value = null
        asked.value = null
        actions.toOpen.value = null
        SingletonImageLoader.get(context).run {
            memoryCache?.clear()
            diskCache?.clear()
        }
    }
}
