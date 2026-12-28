package app.raffdrive.photos

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore.Images
import android.provider.MediaStore.MediaColumns
import java.io.File

/** Puts a photo into the gallery of the phone. Its name begins with "raff-test", so it goes again. */
fun takePhoto(context: Context, name: String, folder: String, bytes: ByteArray): Uri {
    val about = ContentValues().apply {
        put(MediaColumns.DISPLAY_NAME, name)
        put(MediaColumns.MIME_TYPE, "image/jpeg")
        if (Build.VERSION.SDK_INT >= 29) {
            put(MediaColumns.RELATIVE_PATH, folder)
            put(MediaColumns.IS_PENDING, 1)
        } else {
            @Suppress("DEPRECATION")
            val file = File(Environment.getExternalStorageDirectory(), "$folder/$name").apply { parentFile!!.mkdirs() }
            put(@Suppress("DEPRECATION") MediaColumns.DATA, file.path)
        }
    }
    val uri = context.contentResolver.insert(Images.Media.EXTERNAL_CONTENT_URI, about)!!
    context.contentResolver.openOutputStream(uri)!!.use { it.write(bytes) }
    val isReady = ContentValues().apply {
        if (Build.VERSION.SDK_INT >= 29) put(MediaColumns.IS_PENDING, 0) else put(MediaColumns.SIZE, bytes.size)
    }
    context.contentResolver.update(uri, isReady, null, null)
    return uri
}

fun removePhotos(context: Context) {
    val ours = "${MediaColumns.DISPLAY_NAME} like 'raff-test%'"
    context.contentResolver.delete(Images.Media.EXTERNAL_CONTENT_URI, ours, null)
}
