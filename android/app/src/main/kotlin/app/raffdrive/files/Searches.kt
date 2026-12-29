package app.raffdrive.files

import app.raffdrive.api.models.NewSearch
import app.raffdrive.api.models.SavedSearch
import app.raffdrive.api.models.SearchName
import app.raffdrive.api.models.SearchSaved
import app.raffdrive.net.Api
import app.raffdrive.net.json
import app.raffdrive.store.Setting
import app.raffdrive.store.Settings
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.serialization.encodeToString

/** The searches that somebody saved. This phone remembers them, so they are there in the first frame. */
class Searches(private val settings: Settings, life: CoroutineScope, private val api: () -> Api) {
    /** Nothing for the few milliseconds until the phone says it. */
    val now = settings.follow(NAME)
        .map { known ->
            known?.let { runCatching { json.decodeFromString<List<SavedSearch>>(it) }.getOrNull() }.orEmpty()
        }
        .stateIn(life, SharingStarted.Eagerly, null)

    suspend fun load() = say(api().get("searches"))

    suspend fun save(name: String, wanted: Wanted) {
        val new = NewSearch(filters = wanted.address(), name = name)
        val saved: SearchSaved = api().post("searches", new)
        say(now.value.orEmpty() + SavedSearch(new.filters, saved.id, name))
        load()
    }

    suspend fun rename(one: SavedSearch, name: String) {
        api().ask<Unit>("PATCH", "searches/${one.id}", api().say(SearchName(name)))
        say(now.value.orEmpty().map { if (it.id == one.id) it.copy(name = name) else it })
    }

    /** It goes away at once, and comes back if the server says no. */
    suspend fun remove(one: SavedSearch) {
        val before = now.value.orEmpty()
        say(before - one)
        try {
            api().delete<Unit>("searches/${one.id}")
        } catch (error: IOException) {
            say(before)
            throw error
        }
    }

    suspend fun forgetAll() = settings.forget(NAME)

    private suspend fun say(all: List<SavedSearch>) = settings.set(Setting(NAME, json.encodeToString(all)))

    private companion object {
        const val NAME = "searches"
    }
}
