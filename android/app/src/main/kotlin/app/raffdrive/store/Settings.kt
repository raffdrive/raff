package app.raffdrive.store

import androidx.room3.Dao
import androidx.room3.Entity
import androidx.room3.PrimaryKey
import androidx.room3.Query
import androidx.room3.Upsert
import java.time.LocalDate
import kotlinx.coroutines.flow.Flow

/** Small things with a name, such as who is logged in. */
@Entity(tableName = "settings")
data class Setting(@PrimaryKey val name: String, val value: String)

@Dao
interface Settings {
    @Query("select value from settings where name = :name")
    fun follow(name: String): Flow<String?>

    @Query("select value from settings where name = :name")
    suspend fun get(name: String): String?

    @Upsert
    suspend fun set(setting: Setting)

    @Query("delete from settings where name = :name")
    suspend fun forget(name: String)
}

/** True once a day for every name. */
suspend fun Settings.isNewDay(name: String): Boolean {
    val today = "${LocalDate.now()}"
    return (get(name) != today).also { if (it) set(Setting(name, today)) }
}
