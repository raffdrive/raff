package app.raffdrive.news

import android.content.Context
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.News
import app.raffdrive.api.models.NewsKind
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
        NewsKind.shared -> item != null
        NewsKind.virus -> item != null && folder != null
        else -> true
    }

/** Opens what it is about. */
fun Raff.lead(news: News, from: Context) {
    val id = news.item
    when (news.kind) {
        // Its page says what happened, and can delete it.
        NewsKind.virus -> if (id != null) life.launch { openIn(news.folder ?: return@launch, id) }

        NewsKind.newDevice -> actions.toOpen.value = Place.Settings(showsDevices = true)

        NewsKind.shared -> when {
            id == null -> Unit
            news.isFolder -> actions.toOpen.value = Place.Folder(id, news.name.orEmpty())
            isZip(news.name.orEmpty()) -> actions.toOpen.value = Place.Zip(id, news.name.orEmpty())
            else -> life.launch { openIn(Lists.Shared.id, id) }
        }

        // The server itself is looked after on the website.
        NewsKind.diskLow, NewsKind.diskFull, NewsKind.damaged, NewsKind.scannerGone -> life.launch(Dispatchers.Main) {
            val account = login.accountOnceKnown() ?: return@launch
            from.browse("${account.address}admin/server", notices::tell)
        }
    }
}

/** A file that this phone may not know yet: the folder or list has it. */
private suspend fun Raff.openIn(place: String, id: String) = try {
    suspend fun find() = files.these(listOf(id)).firstOrNull()
    val file = find() ?: files.load(place).let { find() }
    if (file == null) notices.tell(resources.getString(R.string.file_gone)) else view(listOf(Line(file)), Line(file))
} catch (error: IOException) {
    notices.tell(resources.explain(error))
}
