package app.raffdrive.store

import androidx.room3.Dao
import androidx.room3.Entity
import androidx.room3.Index
import androidx.room3.Insert
import androidx.room3.OnConflictStrategy
import androidx.room3.PrimaryKey
import androidx.room3.Query
import kotlinx.coroutines.flow.Flow

/** Where a file goes that comes to this phone. */
enum class Goal {
    /** Into the folder "Download" of the phone, where every app finds it. */
    Save,

    /** Into this app, so it opens without a network. */
    Keep,

    /** The same, but nobody waits for it: something changed on the server. */
    Renew
}

/** A file that comes to this phone. It stays in here until it is there, whatever happens. */
@Entity(tableName = "downloads", indices = [Index("step")])
data class Download(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val goal: Goal,
    val item: String,
    val version: String?,
    val name: String,
    val bytes: Long,
    /** The folders that it goes into: `Trip/Day 1`. */
    val folder: String = "",
    val step: Step = Step.Ready,
    /** Where its bytes go, once it began. */
    val place: String? = null,
    /** Why it did not work. */
    val why: String? = null
)

@Dao
interface Downloads {
    @Insert
    suspend fun add(downloads: List<Download>)

    /** What somebody waits for comes first. */
    @Query(
        "select * from downloads where step = 'Ready' order by case goal when 'Renew' then 1 else 0 end, id limit 1"
    )
    suspend fun next(): Download?

    @Query("select exists(select 1 from downloads where step in ('Ready', 'Sending'))")
    suspend fun areThere(): Boolean

    @Query("select place from downloads where id = :id")
    suspend fun placeOf(id: Long): String?

    /** To show them, in the same order as uploads. */
    @Query(
        "select * from downloads where goal != 'Renew' order by case step when 'Failed' then 0 when 'Sending' then 1 " +
            "when 'Done' then 3 else 2 end, id limit :most"
    )
    suspend fun list(most: Int): List<Download>

    /** Nobody asked for the ones that only changed. */
    @Query(
        "select step, count(*) files, sum(bytes) bytes, 0 arrived from downloads where goal != 'Renew' group by step"
    )
    suspend fun count(): List<StepCount>

    @Query("select count(*) from downloads where goal = 'Save' and step = 'Done'")
    suspend fun countSaved(): Int

    @Query("select version from downloads where goal != 'Save' and step in ('Ready', 'Sending')")
    suspend fun comingToStay(): List<String>

    @Query("select place from downloads where place is not null and step != 'Done'")
    suspend fun begun(): List<String>

    @Query("update downloads set step = :step, why = :why where id = :id")
    suspend fun set(id: Long, step: Step, why: String? = null)

    @Query("update downloads set place = :place where id = :id")
    suspend fun begin(id: Long, place: String)

    @Query("update downloads set step = 'Ready' where step = :from")
    suspend fun again(from: Step)

    @Query("delete from downloads where goal = 'Renew' and step in ('Done', 'Failed')")
    suspend fun clearRenewed()

    @Query("delete from downloads where goal != 'Save' and step in ('Ready', 'Failed')")
    suspend fun stopKeeping()

    @Query("delete from downloads")
    suspend fun clear()
}

/** A file or a folder that somebody wants to have on this phone, with everything in it. */
@Entity(tableName = "kept")
data class KeptItem(@PrimaryKey val item: String)

@Dao
interface KeptItems {
    @Query("select item from kept order by rowid desc")
    suspend fun all(): List<String>

    @Query("select count(*) from kept")
    fun count(): Flow<Int>

    @Insert(onConflict = OnConflictStrategy.IGNORE)
    suspend fun add(items: List<KeptItem>)

    /** Never more than [Entries.MANY] at once. */
    @Query("delete from kept where item in (:items)")
    suspend fun remove(items: List<String>)

    @Query("delete from kept")
    suspend fun clear()
}
