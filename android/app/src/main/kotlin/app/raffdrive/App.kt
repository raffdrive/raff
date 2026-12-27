package app.raffdrive

import android.app.Application
import android.content.Context
import android.os.Process
import kotlin.concurrent.thread

class App : Application() {
    val raff by lazy { Raff(this) }

    override fun onCreate() {
        super.onCreate()
        // The process that reads PDFs has nothing of this, and may not.
        if (Process.myUid() != applicationInfo.uid) return
        // Also when the phone wakes us up for a new photo. WorkManager puts its own things in order
        // first, and may forget why it was woken. What waits goes on either way.
        thread { raff }
    }
}

/** The one Raff of this app, for screens and for work in the background. */
val Context.raff get() = (applicationContext as App).raff
