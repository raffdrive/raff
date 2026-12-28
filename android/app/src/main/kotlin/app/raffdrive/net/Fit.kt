package app.raffdrive.net

import java.io.IOException
import kotlinx.coroutines.flow.MutableStateFlow
import okhttp3.Interceptor

/** What a server has to be able to do for this app: its `API` in `server/api/src/device.rs`. */
const val API = 1

/** The header that says so to the server. */
const val APP = "raff-app"

/** Whether this app and the server understand each other. */
enum class Fit { Fine, AppTooOld, ServerTooOld }

class ServerTooOld : IOException()

/** Every answer of the server shows whether it still takes this app. */
fun watch(fit: MutableStateFlow<Fit>) = Interceptor { chain ->
    val answer = chain.proceed(chain.request())
    // Pictures for example come from other places too, and those know nothing about it.
    if (chain.request().header(APP) != null) {
        if (answer.code == 426) fit.value = Fit.AppTooOld else fit.compareAndSet(Fit.AppTooOld, Fit.Fine)
    }
    answer
}
