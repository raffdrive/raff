package app.raffdrive.store

import androidx.room3.Dao
import androidx.room3.Delete
import androidx.room3.Entity
import androidx.room3.Index
import androidx.room3.Insert
import androidx.room3.PrimaryKey
import androidx.room3.Query
import androidx.room3.Transaction
import app.raffdrive.api.models.IfExists

/** Photos that go by themselves have a line of their own, and wait for Wi-Fi if somebody wants that. */
enum class Batch { Mine, Photos }

enum class Step {
    /** A folder that is still being looked through. */
    Reading,

    /** Nobody asked the server yet whether it has this file already. */
    New,

    /** Another file has its name. Somebody has to say what happens. */
    Asked,
    Ready,
    Sending,
    Done,

    /** The server had it already, going by its size and date. */
    Same,
    Skipped,
    Failed
}

/** A file on this phone, and where it goes. It stays in here until it is there, whatever happens. */
@Entity(tableName = "uploads", indices = [Index("batch", "step")])
data class Upload(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val batch: Batch,
    val uri: String,
    /** The ID of the folder they go to. */
    val folder: String,
    /** With the folders it is in: `Trip/Day 1/boat.jpg`. */
    val path: String,
    val isFolder: Boolean = false,
    val bytes: Long = 0,
    val changedAt: Long? = null,
    val ifExists: IfExists = IfExists.newVersion,
    val step: Step = Step.New,
    /** Where the bytes of a big one go, once the server said it. */
    val address: String? = null,
    /** So many bytes of a big one are there for sure. */
    val arrived: Long = 0,
    /** Why it did not work. */
    val why: String? = null,
    /** Another app wrote it. It may write the same file again before this is there, and then the order counts. */
    val isOwn: Boolean = false
)

data class StepCount(val step: Step, val files: Int, val bytes: Long, val arrived: Long)

@Dao
interface Waiting {
    @Insert
    suspend fun add(uploads: List<Upload>)

    @Insert
    suspend fun add(upload: Upload): Long

    @Query(
        "select step, count(*) files, sum(bytes) bytes, sum(arrived) arrived from uploads " +
            "where batch = :batch and (not isFolder or step = 'Failed') group by step"
    )
    suspend fun count(batch: Batch): List<StepCount>

    @Query("select count(*) from uploads where batch = :batch and isFolder and step = 'Done'")
    suspend fun countFolders(batch: Batch): Int

    /** The next ones, all for the same folder. */
    @Query(
        "with free as (select * from uploads it where batch = :batch and step = :step " +
            "and bytes between :least and :most and (not isOwn or not exists (select 1 from uploads old " +
            "where old.batch = :batch and old.step = 'Sending' and old.folder = it.folder and old.path = it.path))) " +
            "select * from free where folder = (select folder from free order by id limit 1) order by id limit :count"
    )
    suspend fun next(batch: Batch, step: Step, least: Long, most: Long, count: Int): List<Upload>

    @Query("select * from uploads where batch = :batch and step = :step order by id limit :count")
    suspend fun some(batch: Batch, step: Step, count: Int): List<Upload>

    /** To show them: what did not work first, then what goes right now, what waits, and what is over. */
    @Query(
        "select * from uploads where batch = :batch and not (isFolder and step in ('Done', 'Reading')) order by " +
            "case step when 'Failed' then 0 when 'Sending' then 1 when 'Done' then 3 when 'Same' then 3 " +
            "when 'Skipped' then 3 else 2 end, id limit :most"
    )
    suspend fun list(batch: Batch, most: Int): List<Upload>

    @Query("select * from uploads where batch = :batch and address is not null and step != 'Done'")
    suspend fun begun(batch: Batch): List<Upload>

    @Query("select uri from uploads where step not in ('Done', 'Same', 'Skipped')")
    suspend fun needed(): List<String>

    @Query("select uri from uploads where step in ('Done', 'Same', 'Skipped')")
    suspend fun over(): List<String>

    /** A newer one of the same file is here, so these need not go any more. */
    @Query(
        "select * from uploads where batch = :batch and isOwn and folder = :folder and path = :path " +
            "and step in ('Ready', 'Failed')"
    )
    suspend fun older(batch: Batch, folder: String, path: String): List<Upload>

    @Delete
    suspend fun forget(uploads: List<Upload>)

    /** Both or none, so there is always one that goes. Says which files nobody needs any more. */
    @Transaction
    suspend fun replaceOlder(new: Upload): List<String> {
        val old = older(new.batch, new.folder, new.path)
        forget(old)
        add(new)
        return old.map { it.uri }
    }

    @Query("update uploads set step = 'Failed', path = :path, why = :why where id = :id")
    suspend fun closed(id: Long, path: String, why: String)

    /** All that was found in this folder of the phone. */
    @Query("delete from uploads where substr(uri, 1, length(:tree)) = :tree and id != :itself")
    suspend fun forgetBelow(tree: String, itself: Long)

    @Query("select uri from uploads where batch = :batch")
    suspend fun all(batch: Batch): List<String>

    /** Never more than [Entries.MANY] at once. */
    @Query("update uploads set step = :step, why = :why where id in (:ids)")
    suspend fun set(ids: List<Long>, step: Step, why: String? = null)

    @Query("update uploads set step = :to where batch = :batch and step = :from")
    suspend fun move(batch: Batch, from: Step, to: Step)

    @Query("update uploads set step = 'Ready', ifExists = :ifExists where batch = :batch and step = 'Asked'")
    suspend fun answer(batch: Batch, ifExists: IfExists)

    /** There is no room for the others either. */
    @Query(
        "update uploads set step = 'Failed', why = :why where batch = :batch and step in ('New', 'Ready', 'Sending')"
    )
    suspend fun failAll(batch: Batch, why: String)

    @Query("update uploads set address = :address, arrived = :arrived where id = :id")
    suspend fun arrived(id: Long, address: String?, arrived: Long)

    @Query(
        "update uploads set uri = :uri, bytes = :bytes, changedAt = :changedAt, address = null, arrived = 0, " +
            "step = 'New' where id = :id"
    )
    suspend fun changed(id: Long, uri: String, bytes: Long, changedAt: Long?)

    @Query("delete from uploads where batch = :batch")
    suspend fun clear(batch: Batch)

    @Query("delete from uploads where batch = :batch and step in ('Done', 'Same', 'Skipped')")
    suspend fun clearDone(batch: Batch)
}
