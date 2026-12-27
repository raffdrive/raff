package app.raffdrive

import android.content.Context
import android.net.Uri
import android.os.Build
import android.util.Log
import app.raffdrive.files.Files
import app.raffdrive.files.pictureLoader
import app.raffdrive.login.Login
import app.raffdrive.login.Safe
import app.raffdrive.login.Who
import app.raffdrive.net.httpClient
import app.raffdrive.store.Batch
import app.raffdrive.store.openStore
import app.raffdrive.ui.ChoiceStore
import app.raffdrive.ui.Notices
import app.raffdrive.ui.explain
import app.raffdrive.uploads.SendWork
import app.raffdrive.uploads.Source
import app.raffdrive.uploads.Uploads
import coil3.SingletonImageLoader
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** Everything that lives as long as the app. Made once, and handed to whoever needs a part of it. */
class Raff(private val context: Context) {
    /** For what goes on while somebody looks at another screen. One thing that breaks stops no other. */
    val life = CoroutineScope(
        SupervisorJob() + Dispatchers.Default +
            CoroutineExceptionHandler { _, error -> Log.e("Raff", "something broke", error) }
    )
    val store = openStore(context)
    val choices = ChoiceStore(store.settings(), life)
    val http = httpClient("Raff/${BuildConfig.VERSION_NAME} (Android ${Build.VERSION.RELEASE}; ${Build.MODEL})")
    val login: Login = Login(store.settings(), http, Safe(), life, ::forgetAll)
    val files = Files(store, life, { login.api }, login::wasLoggedOut)

    val notices = Notices()
    val source = Source(context)
    val uploads = Uploads(
        Batch.Mine, store, source, life, login::apiOnceKnown, { context.resources.explain(it) },
        { runCatching { files.askNow() } }, login::wasLoggedOut, { SendWork.enqueue(context) }
    )

    /** What came from another app with Share, until somebody says where it goes. */
    val shared = MutableStateFlow(emptyList<Uri>())

    /** Somebody looks at the app right now. */
    @Volatile var isSeen = false

    init {
        SingletonImageLoader.setSafe { pictureLoader(it, http, login) }
        life.launch { login.who.collect { if (it is Who.Somebody) uploads.wakeUp() } }
    }

    private suspend fun forgetAll() {
        uploads.cancel()
        files.forgetAll()
        SingletonImageLoader.get(context).run {
            memoryCache?.clear()
            diskCache?.clear()
        }
    }
}
