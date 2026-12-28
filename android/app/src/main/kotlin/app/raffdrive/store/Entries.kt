package app.raffdrive.store

import androidx.room3.ColumnInfo
import androidx.room3.Dao
import androidx.room3.Embedded
import androidx.room3.Entity
import androidx.room3.Index
import androidx.room3.Insert
import androidx.room3.OnConflictStrategy
import androidx.room3.PrimaryKey
import androidx.room3.Query
import app.raffdrive.api.models.FileKind
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.Scan

/** A file or a folder, as the server described it last. */
@Entity(
    tableName = "items",
    indices = [
        Index(
            "folder",
            "isFolder",
            "place",
            orders = [Index.Order.ASC, Index.Order.DESC, Index.Order.ASC]
        )
    ]
)
data class Entry(
    @PrimaryKey val id: String,
    val name: String,
    /** Its place in a list by name, so nothing has to be sorted while somebody waits. */
    val place: String,
    val isFolder: Boolean,
    /** Nothing if this person may not open the folder it is in. */
    val folder: String?,
    val drive: String,
    val level: Level,
    val bytes: Long,
    val changedAt: Long,
    val changedBy: String?,
    val version: String?,
    val kind: FileKind?,
    val scan: Scan?,
    val hasSmall: Boolean,
    val hasLarge: Boolean,
    val hasLink: Boolean,
    val isStarred: Boolean,
    val sharedWith: Long,
    /** The IDs of the tags that this person gave to it, with a space between them. */
    @ColumnInfo(defaultValue = "") val tags: String = ""
) {
    val tagIds get() = tags.split(' ').filter { it.isNotEmpty() }
}

/** A folder whose content this phone knows, or one of the lists of [Listed]. */
@Entity(tableName = "known")
data class Known(
    @PrimaryKey val id: String,
    val level: Level,
    /** Not only the first part of it. */
    val isWhole: Boolean,
    /** When the server said it, in milliseconds. 0 means that it has to say it again. */
    val askedAt: Long
)

/** A line of a list that is no folder: what is shared, starred, recent or public. */
@Entity(tableName = "lists", primaryKeys = ["list", "position"])
data class Listed(
    val list: String,
    val position: Int,
    val item: String,
    val folderName: String?,
    val sharedBy: String?,
    val openedAt: Long?,
    val hasPassword: Boolean,
    val expiresAt: Long?,
    /** How often somebody opened a public link. */
    @ColumnInfo(defaultValue = "0") val opened: Long = 0
)

/** What a list shows. In a folder there is nothing more to say than the file itself. */
data class Line(@Embedded val item: Entry, @Embedded val listed: Listed? = null)

/** Folders, files and lists. Never ask for more than [MANY] by their IDs: old phones refuse that. */
@Dao
interface Entries {
    @Query("select * from items where folder = :folder order by isFolder desc, place limit :most")
    suspend fun inFolder(folder: String, most: Int): List<Entry>

    @Query("select id from items where folder = :folder")
    suspend fun idsIn(folder: String): List<String>

    @Query("select * from items where id in (:ids)")
    suspend fun these(ids: List<String>): List<Entry>

    /** With `%` for anything, and `!` before a `%` or `_` that somebody typed. */
    @Query("select * from items where name like :pattern escape '!' order by isFolder desc, place limit :most")
    suspend fun named(pattern: String, most: Int): List<Entry>

    @Query("select * from lists join items on items.id = lists.item where list = :list order by position")
    suspend fun inList(list: String): List<Line>

    @Query("select * from known where id = :id")
    suspend fun known(id: String): Known?

    @Query("select id from known where askedAt = 0 and id in (select id from items) limit 1")
    suspend fun anOldFolder(): String?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun save(items: List<Entry>)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun save(known: Known)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun saveLines(lines: List<Listed>)

    @Query("delete from lists where list = :list")
    suspend fun clearList(list: String)

    @Query("update known set askedAt = 0")
    suspend fun makeAllOld()

    /** This folder and everything below it has to be asked for again. */
    @Query(
        "with recursive below(id) as (select :id union select items.id from items join below " +
            "on items.folder = below.id where items.isFolder) update known set askedAt = 0 where id in below"
    )
    suspend fun makeOld(id: String)

    // Everything below a folder goes with it.
    @Query(
        "with recursive below(id) as (select :id union select items.id from items join below " +
            "on items.folder = below.id) delete from known where id in below"
    )
    suspend fun forgetKnown(id: String)

    @Query(
        "with recursive below(id) as (select :id union select items.id from items join below " +
            "on items.folder = below.id) delete from items where id in below"
    )
    suspend fun forgetItems(id: String)

    @Query("delete from items")
    suspend fun forgetAllItems()

    @Query("delete from known")
    suspend fun forgetAllKnown()

    @Query("delete from lists")
    suspend fun forgetAllLists()

    companion object {
        const val MANY = 500
    }
}
