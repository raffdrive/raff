package app.raffdrive.store

import androidx.room3.Dao
import androidx.room3.Entity
import androidx.room3.PrimaryKey
import androidx.room3.Query
import androidx.room3.Upsert
import kotlinx.coroutines.flow.Flow

/** A photo or film that was taken care of already, so it never goes twice, even if somebody moves it on the server. */
@Entity(tableName = "photos")
data class Photo(@PrimaryKey val uri: String, val changedAt: Long, val bytes: Long)

@Dao
interface Photos {
    @Query("select * from photos")
    suspend fun all(): List<Photo>

    @Query("select count(*) from photos")
    fun count(): Flow<Int>

    @Upsert
    suspend fun add(photos: List<Photo>)

    /** The phone finds it again, if it is still there. */
    @Query("delete from photos where uri = :uri")
    suspend fun forget(uri: String)

    @Query(
        "delete from photos where uri in " +
            "(select uri from uploads where batch = 'Photos' and step not in ('Done', 'Same', 'Skipped'))"
    )
    suspend fun forgetUnfinished()

    @Query("delete from photos")
    suspend fun clear()
}
