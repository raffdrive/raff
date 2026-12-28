package app.raffdrive.store

import android.database.sqlite.SQLiteDatabase
import androidx.room3.Room
import androidx.sqlite.driver.AndroidSQLiteDriver
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

/** Whoever gets a new version of the app keeps what is on the phone, above all the uploads that wait. */
class StoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val name = "an-old-one"

    @Before fun begin() = end()

    @After fun end() {
        context.deleteDatabase(name)
    }

    /** As the first version made it. */
    private fun makeOld(fill: SQLiteDatabase.() -> Unit) {
        val assets = InstrumentationRegistry.getInstrumentation().context.assets
        val text = assets.open("app.raffdrive.store.Store/1.json").use { it.reader().readText() }
        val database = JSONObject(text).getJSONObject("database")
        context.openOrCreateDatabase(name, 0, null).use { db ->
            for (table in database.getJSONArray("entities").objects()) {
                val all = listOf(table) + (table.optJSONArray("indices")?.objects() ?: emptyList())
                for (it in all) {
                    db.execSQL(it.getString("createSql").replace("\${TABLE_NAME}", table.getString("tableName")))
                }
            }
            val queries = database.getJSONArray("setupQueries")
            for (at in 0..<queries.length()) db.execSQL(queries.getString(at))
            db.fill()
            db.version = 1
        }
    }

    private fun JSONArray.objects() = (0..<length()).map(::getJSONObject)

    @Test fun keepsEverythingFromTheFirstVersion() = runBlocking {
        makeOld {
            execSQL("insert into settings values ('who', 'Sam')")
            execSQL(
                "insert into uploads (batch, uri, folder, path, isFolder, bytes, ifExists, step, arrived, isOwn) " +
                    "values ('Mine', 'content://a', 'top', 'later.jpg', 0, 9, 'newVersion', 'Ready', 0, 0)"
            )
            execSQL("insert into known values ('top', 'owner', 1, 5)")
            execSQL(
                "insert into items values ('a', 'Boat.pdf', 'boat', 0, 'top', 'd', 'owner', 7, 1, null, 'v', null, " +
                    "null, 0, 0, 0, 1, 0)"
            )
            execSQL("insert into lists values ('links', 0, 'a', null, null, null, 0, null)")
        }
        val store = Room.databaseBuilder<Store>(context, name).setDriver(AndroidSQLiteDriver()).build()
        try {
            assertEquals("Sam", store.settings().get("who"))
            val line = store.entries().inList("links").single()
            assertEquals("Boat.pdf", line.item.name)
            assertEquals(emptyList<String>(), line.item.tagIds)
            assertEquals(0L, line.listed?.opened)
            // It asks the server once more, because the old version did not know what tags are.
            assertEquals(0L, store.entries().known("top")?.askedAt)
            assertEquals("later.jpg", store.waiting().some(Batch.Mine, Step.Ready, 9).single().path)
        } finally {
            store.close()
        }
    }
}
