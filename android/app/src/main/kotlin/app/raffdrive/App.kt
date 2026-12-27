package app.raffdrive

import android.app.Application
import android.content.Context

class App : Application() {
    val raff by lazy { Raff(this) }
}

/** The one Raff of this app, for screens and for work in the background. */
val Context.raff get() = (applicationContext as App).raff
