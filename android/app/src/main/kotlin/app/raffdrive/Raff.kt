package app.raffdrive

import android.content.Context
import android.os.Build
import android.util.Log
import app.raffdrive.files.Files
import app.raffdrive.files.pictureLoader
import app.raffdrive.login.Login
import app.raffdrive.login.Safe
import app.raffdrive.net.httpClient
import app.raffdrive.store.openStore
import app.raffdrive.ui.ChoiceStore
import coil3.SingletonImageLoader
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

/** Everything that lives as long as the app. Made once, and handed to whoever needs a part of it. */
class Raff(context: Context) {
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

    init {
        SingletonImageLoader.setSafe { pictureLoader(it, http, login) }
    }

    private suspend fun forgetAll() {
        files.forgetAll()
        SingletonImageLoader.get(context).run {
            memoryCache?.clear()
            diskCache?.clear()
        }
    }

    private val context = context.applicationContext
}
