package app.raffdrive.files

import app.raffdrive.api.models.Above
import app.raffdrive.api.models.ChangedItem
import app.raffdrive.api.models.Changes
import app.raffdrive.api.models.Drive
import app.raffdrive.api.models.Folder
import app.raffdrive.api.models.Found
import app.raffdrive.api.models.Inside
import app.raffdrive.api.models.Item
import app.raffdrive.api.models.Level
import app.raffdrive.api.models.NewPlace
import app.raffdrive.net.json
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit.SECONDS
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okio.Buffer

/** A server with folders in memory, which counts what it is asked. */
class FakeRaff : Dispatcher() {
    val items = LinkedHashMap<String, Found>()
    val asked = CopyOnWriteArrayList<String>()
    private val changes = ArrayList<String>()
    var recent = listOf<String>()
    var drives = listOf<Drive>()
    var inside: () -> Inside = { Inside(emptyList(), false, 0) }
    var similar: () -> Inside = { Inside(emptyList(), false, 0) }
    var isLost = false
    var isOther = false

    /** It says no to every change of these. */
    val refused = HashSet<String>()

    /** Runs before every change. */
    var before: () -> Unit = {}

    /** Runs once, before the second part of a folder is sent. */
    var between: () -> Unit = {}

    fun put(
        id: String,
        name: String,
        folder: String = "top",
        isFolder: Boolean = false,
        bytes: Long = 1,
        version: String = "v"
    ) {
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
            tags = emptyList(),
            version = version,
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
        if (isStarting) return MockResponse(code = 404, body = "404 page not found")
        if (isLost) return MockResponse(code = 503)
        if (path.startsWith("items/")) return change(request, path.split('/')[1])
        return when {
            path == "changes" -> say(whatChanged(request.url.queryParameter("after")))
            path == "search" -> search(request)
            path == "search/inside" -> say(inside())
            path == "search/similar" -> say(similar())
            path == "recent" -> say(recent.map(items::getValue))
            path == "drives" -> say(drives)
            path.endsWith("/content") -> content(path.split('/')[1], request)
            path.startsWith("folders/") -> folder(path.substringAfter('/'), request)
            else -> no(404)
        }
    }

    private fun search(request: RecordedRequest): MockResponse {
        fun ask(name: String) = request.url.queryParameter(name)
        searched += request.url.encodedQuery.orEmpty()
        val found = items.values.filter {
            ask("text").orEmpty() in it.name &&
                (ask("in") ?: it.folder?.id) == it.folder?.id
        }
        return say(found.drop(ask("skip")?.toInt() ?: 0).take(Search.PAGE))
    }

    /** What the searches asked for. */
    val searched = CopyOnWriteArrayList<String>()

    private fun no(code: Int) = MockResponse(code = code, body = """{"message":"Not yours."}""")

    /** A proxy answers for us, and knows nothing. */
    var isStarting = false

    /** So many bytes come until the connection breaks, once. */
    var breaksAfter: Int? = null

    /** What is in a file, as many bytes as it has. */
    fun contentOf(id: String) = items.getValue(id).let { file -> ByteArray(file.bytes.toInt()) { (it * 7).toByte() } }

    private fun content(id: String, request: RecordedRequest): MockResponse {
        if (id !in items) return no(404)
        if (id in refused) return no(403)
        val from = request.headers["Range"]?.filter(Char::isDigit)?.toInt()
        asked += "$id from ${from ?: 0}"
        val rest = contentOf(id).drop(from ?: 0).toByteArray()
        val answer = MockResponse.Builder().code(if (from == null) 200 else 206).body(Buffer().write(rest))
        breaksAfter?.let { answer.onResponseBody(SocketEffect.CloseSocket()).throttleBody(it.toLong(), 1, SECONDS) }
        breaksAfter = null
        return answer.build()
    }

    private val bin = HashMap<String, Found>()

    private fun change(request: RecordedRequest, id: String): MockResponse {
        before()
        if (id in refused) return no(403)
        val it = items[id] ?: bin.remove(id) ?: return no(404)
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
        if (id != "top" && id !in items) return no(404)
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
                generateSequence(id) { items[it]?.folder?.id }.toList().reversed()
                    .map { Above(it, items[it]?.name.orEmpty()) },
                place,
                "d",
                items[id]
            )
        )
    }

    var unseen = 0L

    private fun whatChanged(after: String?): Changes {
        val next = "${changes.size}"
        if (after == null || isOther) return Changes(emptyList(), false, emptyList(), next, isOther, unseen)
        val ids = changes.drop(after.toInt())
        return Changes(
            ids.map { ChangedItem("d", items[it]?.folder?.id, null, it, "saved") },
            false,
            ids.distinct().mapNotNull(items::get),
            next,
            false,
            unseen
        )
    }

    private fun plain(it: Found) = Item(
        it.bytes, it.changedAt, it.changedBy, it.fileKind, it.hasLarge, it.hasLink, it.hasSmall, it.id, it.isFolder,
        it.isStarred, it.name, it.scan, it.sharedWith, it.tags, it.version
    )

    private inline fun <reified T> say(it: T) = MockResponse(body = json.encodeToString(it))
}
