package app.raffdrive.files

import app.raffdrive.api.models.Above
import app.raffdrive.api.models.ChangedItem
import app.raffdrive.api.models.Changes
import app.raffdrive.api.models.Folder
import app.raffdrive.api.models.Found
import app.raffdrive.api.models.Inside
import app.raffdrive.api.models.Item
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.NewPlace
import app.raffdrive.net.json
import java.util.concurrent.CopyOnWriteArrayList
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest

/** A server with folders in memory, which counts what it is asked. */
class FakeRaff : Dispatcher() {
    val items = LinkedHashMap<String, Found>()
    val asked = CopyOnWriteArrayList<String>()
    private val changes = ArrayList<String>()
    var recent = listOf<String>()
    var inside: () -> Inside = { Inside(emptyList(), 0) }
    var isLost = false
    var isOther = false

    /** It says no to every change of these. */
    val refused = HashSet<String>()

    /** Runs before every change. */
    var before: () -> Unit = {}

    /** Runs once, before the second part of a folder is sent. */
    var between: () -> Unit = {}

    fun put(id: String, name: String, folder: String = "top", isFolder: Boolean = false, bytes: Long = 1) {
        items[id] = Found(
            bytes = bytes,
            changedAt = "2026-01-02T03:04:05Z",
            changedBy = "Sam",
            fileKind = null,
            hasLarge = false,
            hasLink = false,
            hasSmall = false,
            id = id,
            isFolder = isFolder,
            isStarred = false,
            name = name,
            scan = null,
            sharedWith = 0,
            version = "v",
            drive = "d",
            folder = Above(folder, folder),
            level = Level.owner,
            link = null,
            openedAt = null,
            sharedBy = null
        )
        changes += id
    }

    fun remove(id: String) {
        items -= id
        changes += id
    }

    override fun dispatch(request: RecordedRequest): MockResponse {
        val path = request.url.encodedPath.removePrefix("/api/")
        asked += path
        if (isLost) return MockResponse(code = 503)
        if (path.startsWith("items/")) return change(request, path.split('/')[1])
        return when {
            path == "changes" -> say(whatChanged(request.url.queryParameter("after")))
            path == "search" -> say(items.values.filter { request.url.queryParameter("text")!! in it.name })
            path == "search/inside" -> say(inside())
            path == "recent" -> say(recent.map(items::getValue))
            path == "drives" -> say(emptyList<String>())
            path.startsWith("folders/") -> folder(path.substringAfter('/'), request)
            else -> MockResponse(code = 404)
        }
    }

    private val bin = HashMap<String, Found>()

    private fun change(request: RecordedRequest, id: String): MockResponse {
        before()
        if (id in refused) return MockResponse(code = 403)
        val it = items[id] ?: bin.remove(id) ?: return MockResponse(code = 404)
        when {
            request.method == "DELETE" -> bin[id] = it

            request.method == "POST" -> items[id] = it

            request.method == "PATCH" -> {
                val new = json.decodeFromString<NewPlace>(request.body!!.utf8())
                items[id] = it.copy(name = new.name ?: it.name, folder = new.folder?.let { Above(it, it) } ?: it.folder)
            }
        }
        if (id in bin) items -= id
        changes += id
        return MockResponse(code = 204)
    }

    private fun folder(id: String, request: RecordedRequest): MockResponse {
        if (id != "top" && id !in items) return MockResponse(code = 404)
        val from = request.url.queryParameter("after")?.toInt() ?: 0
        val end = from + request.url.queryParameter("most")!!.toInt()
        val place = "${changes.size}"
        val all = items.values.filter { it.folder?.id == id }.map(::plain)
        if (from > 0) {
            between()
            between = {}
        }
        return say(
            Folder(
                all.drop(from).take(end - from),
                Level.owner,
                if (end <
                    all.size
                ) {
                    "$end"
                } else {
                    null
                },
                emptyList(),
                place,
                "d",
                items[id]
            )
        )
    }

    private fun whatChanged(after: String?): Changes {
        val next = "${changes.size}"
        if (after == null || isOther) return Changes(emptyList(), false, emptyList(), next, isOther)
        val ids = changes.drop(after.toInt())
        return Changes(
            ids.map { ChangedItem("d", items[it]?.folder?.id, null, it, "saved") },
            false,
            ids.distinct().mapNotNull(items::get),
            next,
            false
        )
    }

    private fun plain(it: Found) = Item(
        it.bytes, it.changedAt, it.changedBy, it.fileKind, it.hasLarge, it.hasLink, it.hasSmall, it.id, it.isFolder,
        it.isStarred, it.name, it.scan, it.sharedWith, it.version
    )

    private inline fun <reified T> say(it: T) = MockResponse(body = json.encodeToString(it))
}
