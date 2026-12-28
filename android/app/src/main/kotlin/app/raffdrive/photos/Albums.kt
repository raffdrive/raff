package app.raffdrive.photos

import android.content.ContentUris
import android.content.Context
import android.net.Uri
import android.provider.MediaStore.Images
import android.provider.MediaStore.MediaColumns
import android.provider.MediaStore.Video

/** A photo or film that the phone knows. */
data class Shot(
    val uri: Uri,
    val name: String,
    val bytes: Long,
    val changedAt: Long,
    /** Nothing if the phone does not know it, such as for a picture that somebody sent. */
    val takenAt: Long?,
    /** Since when this phone has it. */
    val addedAt: Long,
    val album: String
)

data class Album(
    val id: String,
    val name: String,
    val count: Int,
    val bytes: Long,
    /** Of these, how many did not go to the server yet? */
    val new: Int,
    val newBytes: Long,
    val isCamera: Boolean,
    val cover: Uri
)

/** What is in the gallery of this phone. */
class Gallery(private val context: Context) {
    private class Found(val shot: Shot, val albumName: String, val path: String)

    /** The newest first. */
    fun shots(): List<Shot> = read().map(Found::shot).sortedByDescending { it.takenAt ?: it.changedAt }

    /** The camera first, then the one with the most in it. */
    fun albums(isNew: (Shot) -> Boolean): List<Album> = read().groupBy { it.shot.album }.map { (id, some) ->
        val newest = some.maxBy { it.shot.changedAt }
        val new = some.filter { isNew(it.shot) }
        Album(
            id,
            newest.albumName,
            some.size,
            some.sumOf { it.shot.bytes },
            new.size,
            new.sumOf { it.shot.bytes },
            some.any(::isFromCamera),
            newest.shot.uri
        )
    }.sortedWith(compareByDescending(Album::isCamera).thenByDescending(Album::count))

    /** Every maker names it in another way, but it is always in DCIM. Some put screenshots there too. */
    private fun isFromCamera(it: Found) =
        "/DCIM/" in it.path && !it.albumName.contains("screenshot", ignoreCase = true)

    private fun read() = read(Images.Media.EXTERNAL_CONTENT_URI) + read(Video.Media.EXTERNAL_CONTENT_URI)

    @Suppress("DEPRECATION") // only to look at: where it is, no phone says in another way before Android 10
    private fun read(from: Uri): List<Found> {
        val asked = arrayOf(
            MediaColumns._ID,
            MediaColumns.DISPLAY_NAME,
            MediaColumns.SIZE,
            MediaColumns.DATE_MODIFIED,
            Images.ImageColumns.DATE_TAKEN,
            Images.ImageColumns.BUCKET_ID,
            Images.ImageColumns.BUCKET_DISPLAY_NAME,
            MediaColumns.DATA,
            MediaColumns.DATE_ADDED
        )
        val all = ArrayList<Found>()
        context.contentResolver.query(from, asked, null, null, null)?.use { row ->
            while (row.moveToNext()) {
                val bytes = row.getLong(2)
                val album = row.getString(5)
                if (bytes <= 0 || album == null) continue // not finished yet
                val shot = Shot(
                    uri = ContentUris.withAppendedId(from, row.getLong(0)),
                    name = row.getString(1) ?: continue,
                    bytes = bytes,
                    // Some apps on old phones do not say the first one.
                    changedAt = (row.getLong(3).takeIf { it > 0 } ?: row.getLong(8)) * 1000,
                    takenAt = row.getLong(4).takeIf { it > 0 },
                    addedAt = row.getLong(8) * 1000,
                    album = album
                )
                all += Found(shot, row.getString(6) ?: "", row.getString(7) ?: "")
            }
        }
        return all
    }
}
