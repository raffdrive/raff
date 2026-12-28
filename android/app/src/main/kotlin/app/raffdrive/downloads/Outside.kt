package app.raffdrive.downloads

import android.Manifest.permission.WRITE_EXTERNAL_STORAGE
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.storage.StorageManager
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import androidx.core.net.toUri
import app.raffdrive.files.split
import app.raffdrive.files.typeOf
import app.raffdrive.net.NoRoom
import java.io.File
import java.io.FileNotFoundException
import java.io.FileOutputStream
import java.io.IOException
import java.io.OutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** The phone gives up what it does not need itself, such as copies that other apps can load again. */
fun Context.makeRoom(place: File, bytes: Long) = getSystemService(StorageManager::class.java).run {
    try {
        if (bytes > 0) allocateBytes(getUuidForPath(place), bytes)
    } catch (error: IOException) {
        throw NoRoom(error)
    }
}

/** The folder "Download" of the phone, where every app finds what is in it. */
class Outside(private val context: Context) {
    @Suppress("DEPRECATION") // for looking, and for phones before Android 10
    private val home = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
    private val resolver = context.contentResolver
    private val isNew = Build.VERSION.SDK_INT >= 29

    /** Before Android 10, somebody has to allow it first. */
    val isAllowed get() = isNew || context.checkSelfPermission(WRITE_EXTERNAL_STORAGE) == PERMISSION_GRANTED

    /** `Trip`, or `Trip (1)` if there is one. */
    fun freeFolder(name: String): String = generateSequence(0) { it + 1 }
        .map { if (it == 0) name else "$name ($it)" }.first { !home.resolve(it).exists() }

    /** Nobody else sees it until it is whole. */
    fun begin(folder: String, name: String, bytes: Long): String {
        context.makeRoom(home, bytes)
        return if (isNew) beginNew(folder, name) else beginOld(folder, name)
    }

    @RequiresApi(29)
    private fun beginNew(folder: String, name: String): String = try {
        beginAs(folder, name)
    } catch (_: IllegalStateException) {
        beginAs(folder, another(name))
    }

    /** Android counts up to "Boat (32).jpg", and then it gives up. */
    private fun another(name: String): String {
        val (first, ending) = split(name)
        return "$first ${SimpleDateFormat("yyyy-MM-dd HH-mm-ss-SSS", Locale.ROOT).format(Date())}$ending"
    }

    @RequiresApi(29)
    private fun beginAs(folder: String, name: String): String {
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/$folder")
            put(MediaStore.Downloads.MIME_TYPE, typeOf(name))
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        try {
            val place = "${resolver.insert(all(), values) ?: throw IOException("no place for it")}"
            // Android 10 gives the same name away twice, as long as there is no file.
            open(place, false).close()
            return place
        } catch (error: IllegalArgumentException) {
            throw IOException(error)
        }
    }

    private fun beginOld(folder: String, name: String): String {
        val place = home.resolve(folder).apply { mkdirs() }
        val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
        return generateSequence(0) { it + 1 }
            .map { if (it == 0) name else "${name.take(dot)} ($it)${name.drop(dot)}" }
            .map(place::resolve).first { !it.exists() && File("$it.part").createNewFile() }.path
    }

    /** So many bytes are there. Nothing if it is gone. */
    fun lengthOf(place: String): Long? = if (isNew) {
        try {
            resolver.openFileDescriptor(place.toUri(), "r")?.use { it.statSize }
        } catch (_: FileNotFoundException) {
            null
        } catch (_: SecurityException) {
            null
        }
    } else {
        listOf(File("$place.part"), File(place)).find { it.exists() }?.length()
    }

    fun open(place: String, isRest: Boolean): OutputStream = if (isNew) {
        resolver.openOutputStream(place.toUri(), if (isRest) "wa" else "wt") ?: throw FileNotFoundException(place)
    } else {
        FileOutputStream("$place.part", isRest)
    }

    /** It is on this phone already, only not where others see it. */
    fun take(place: String, file: File) = open(place, false).use { out ->
        try {
            file.inputStream().use { it.copyTo(out) }
        } catch (error: IOException) {
            throw NoRoom(error)
        }
    }

    fun finish(place: String) {
        if (isNew) {
            val done = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
            try {
                resolver.update(place.toUri(), done, null, null)
            } catch (_: IllegalStateException) {
                done.put(MediaStore.Downloads.DISPLAY_NAME, another(nameOf(place)))
                resolver.update(place.toUri(), done, null, null)
            }
        } else {
            val part = File("$place.part")
            if (part.exists() && !part.renameTo(File(place))) throw IOException("it cannot get its name")
            MediaScannerConnection.scanFile(context, arrayOf(place), null, null)
        }
    }

    private fun nameOf(place: String): String =
        resolver.query(place.toUri(), arrayOf(MediaStore.Downloads.DISPLAY_NAME), null, null, null)
            ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "Raff"

    fun forget(place: String) {
        if (isNew) resolver.delete(place.toUri(), null, null) else File("$place.part").delete()
    }

    @RequiresApi(29)
    private fun all(): Uri = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
}
