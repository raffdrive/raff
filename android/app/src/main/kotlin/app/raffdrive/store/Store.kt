package app.raffdrive.store

import android.content.Context
import androidx.room3.Database
import androidx.room3.Room
import androidx.room3.RoomDatabase
import androidx.sqlite.driver.AndroidSQLiteDriver

/**
 * What this phone remembers. Everything the screens show comes from here, so it is there at once. Uploads
 * that wait are in here too: a new `version` always needs a migration, and never begins with an empty one.
 */
@Database(
    entities = [
        Setting::class, Entry::class, Known::class, Listed::class, Upload::class, Photo::class, Download::class,
        KeptItem::class
    ],
    version = 1
)
abstract class Store : RoomDatabase() {
    abstract fun settings(): Settings
    abstract fun entries(): Entries
    abstract fun waiting(): Waiting
    abstract fun photos(): Photos
    abstract fun downloads(): Downloads
    abstract fun kept(): KeptItems
}

fun openStore(context: Context): Store =
    Room.databaseBuilder<Store>(context, "raff").setDriver(AndroidSQLiteDriver()).build()
