package app.raffdrive.news

import android.content.Context
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.Kind
import app.raffdrive.api.models.News
import app.raffdrive.files.Lists
import app.raffdrive.files.isZip
import app.raffdrive.settings.browse
import app.raffdrive.store.Line
import app.raffdrive.ui.explain
import app.raffdrive.view.view
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Whether there is something to open. */
val News.leads
    get() = when (kind) {
        Kind.shared -> item != null
        Kind.virus -> false
        else -> true
    }

/** Opens what it is about. */
fun Raff.lead(news: News, from: Context) {
    val id = news.item
    when (news.kind) {
        Kind.virus -> Unit

        Kind.newDevice -> actions.toOpen.value = Place.Settings(showsDevices = true)

        Kind.shared -> when {
            id == null -> Unit
            news.isFolder -> actions.toOpen.value = Place.Folder(id, news.name.orEmpty())
            isZip(news.name.orEmpty()) -> actions.toOpen.value = Place.Zip(id, news.name.orEmpty())
            else -> life.launch { openShared(id) }
        }

        // The server itself is looked after on the website.
        Kind.diskLow, Kind.diskFull, Kind.damaged, Kind.scannerGone -> life.launch(Dispatchers.Main) {
            val account = login.accountOnceKnown() ?: return@launch
            from.browse("${account.address}admin/server", notices::tell)
        }
    }
}

private suspend fun Raff.openShared(id: String) = try {
    suspend fun find() = files.these(listOf(id)).firstOrNull()
    val file = find() ?: files.load(Lists.Shared).let { find() }
    if (file == null) notices.tell(resources.getString(R.string.file_gone)) else view(listOf(Line(file)), Line(file))
} catch (error: IOException) {
    notices.tell(resources.explain(error))
}
