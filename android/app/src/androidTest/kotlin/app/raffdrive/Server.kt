package app.raffdrive

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Paint
import android.graphics.pdf.PdfDocument
import android.util.Base64
import androidx.core.graphics.createBitmap
import androidx.core.net.toUri
import androidx.test.platform.app.InstrumentationRegistry
import app.raffdrive.api.models.Added
import app.raffdrive.api.models.LetIn
import app.raffdrive.api.models.Login as Credentials
import app.raffdrive.api.models.NewDrive
import app.raffdrive.api.models.NewFolder
import app.raffdrive.api.models.NewPlace
import app.raffdrive.api.models.Outcome
import app.raffdrive.api.models.SharedDrive
import app.raffdrive.login.Who
import app.raffdrive.net.Api
import java.io.ByteArrayOutputStream
import java.security.MessageDigest
import java.util.concurrent.CopyOnWriteArrayList
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.RequestBody.Companion.toRequestBody
import org.junit.Assume.assumeTrue

/** A real Raff, for tests that use the whole app. Run them with `-e server http://… -e email … -e password …`. */
class Server(private val raff: Raff) {
    private val given = InstrumentationRegistry.getArguments()
    private val cookies = object : CookieJar {
        val all = CopyOnWriteArrayList<Cookie>()
        override fun loadForRequest(url: HttpUrl) = all.toList()
        override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
            all += cookies
        }
    }

    /** Asks like the website does. */
    lateinit var web: Api
        private set

    /** Once for all tests: the server does not like it when somebody tries very often. */
    fun logIn() {
        if (known == null) known = comeIn()
        web = known!!
    }

    /** The browser is not a part of this. What the page for apps does in it, this does here. */
    private fun comeIn(): Api = runBlocking {
        val address = given.getString("server")
        assumeTrue("needs a real Raff", address != null)
        val web = Api(address!!.toHttpUrl(), OkHttpClient.Builder().cookieJar(cookies).build())
        web.post<JsonObject, _>("login", Credentials(given.getString("email")!!, given.getString("password")!!))
        // The app goes through something that a test can switch off.
        val way = address.toHttpUrl().run { Relay(host, port) }.also { relay = it }
        val page = raff.login.leave(raff.login.find(way.address))
        val code = web.post<JsonObject, _>("app/let-in", LetIn("Test", page.getQueryParameter("secret")!!))
        raff.login.comeBack("app.raffdrive:/login?code=${code.getValue("code").jsonPrimitive.content}".toUri())
        raff.login.who.first { it is Who.Somebody }
        web
    }

    /** It is still them. Also this happens in the browser. */
    fun prove() = runBlocking<Unit> {
        val page = raff.login.leaveToProve()
        val code = web.post<JsonObject, _>("app/prove", LetIn("Test", page.getQueryParameter("secret")!!))
        raff.login.comeBack("app.raffdrive:/login?code=${code.getValue("code").jsonPrimitive.content}".toUri())
    }

    fun forget() {
        known = null
        cookies.all.clear()
    }

    /** As if the phone had no network. */
    fun lose(isLost: Boolean) {
        relay!!.isLost = isLost
    }

    /** With another phone, of which nobody heard before. */
    fun logInElsewhere(name: String) = runBlocking<Unit> {
        val secret = "a".repeat(43)
        val asked = MessageDigest.getInstance("SHA-256").digest(secret.toByteArray())
        val sent = Base64.encodeToString(asked, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
        val code = web.post<JsonObject, _>("app/let-in", LetIn(name, sent)).getValue("code").jsonPrimitive.content
        Api(web.address, OkHttpClient()).comeIn(code, secret)
    }

    val email get() = given.getString("email")!!

    fun top() = (raff.login.who.value as Who.Somebody).account.folder

    private companion object {
        var known: Api? = null
        var relay: Relay? = null
    }

    private val made = ArrayList<String>()
    private val drives = ArrayList<NewDrive>()

    fun folder(name: String, inside: String = top()) =
        runBlocking { web.post<Added, _>("folders/$inside/folders", NewFolder(name)).id }.also { made += it }

    /** Its folder. */
    fun sharedDrive(name: String): String = runBlocking {
        web.post<NewDrive, _>("admin/drives", SharedDrive(name)).run {
            drives += this
            folder
        }
    }

    suspend fun idOf(folder: String, name: String) = web.folder(folder, null, 100).items.single { it.name == name }.id

    /** All files below this folder of "My files". */
    suspend fun namesIn(name: String): List<String> = below(idOf(top(), name))

    private suspend fun below(folder: String): List<String> = web.folder(folder, null, 100).items.flatMap {
        if (it.isFolder) below(it.id) else listOf(it.name)
    }

    suspend fun has(name: String) = web.folder(top(), null, 100).items.any { it.name == name }

    suspend fun rename(name: String, new: String): Unit =
        web.ask("PATCH", "items/${idOf(top(), name)}", web.say(NewPlace(name = new)))

    suspend fun remove(name: String) = runCatching { web.delete<Unit>("items/${idOf(top(), name)}") }

    suspend fun contentOf(file: String): String =
        web.send(web.request(web.at("files/$file/content")).build()) { it.body.string() }

    fun clean() = runBlocking {
        for (id in made) runCatching { web.delete<Unit>("items/$id") }
        for (drive in drives) {
            runCatching {
                // Only an empty one can go, and its bin counts too.
                for (item in web.folder(drive.folder, null, 100).items) {
                    web.delete<Unit>("items/${item.id}")
                    web.delete<Unit>("trash/${item.id}")
                }
                web.delete<Unit>("admin/drives/${drive.id}")
            }
        }
    }

    fun file(folder: String, name: String, bytes: ByteArray): String = runBlocking {
        val body = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("files", """[{"path":"$name"}]""").addFormDataPart("file", name, bytes.toRequestBody())
            .build()
        web.ask<List<Outcome>>("POST", "folders/$folder/files", body).single().id!!
    }
}

/** A new name for every run, and at the top of the list. */
fun own(name: String) = "0 $name ${System.nanoTime() % 1_000_000}"

fun picture(ink: Int, width: Int = 1200, height: Int = 900) = ByteArrayOutputStream().also {
    val image = createBitmap(width, height)
    image.eraseColor(ink)
    image.compress(Bitmap.CompressFormat.JPEG, 80, it)
}.toByteArray()

fun pdf(pages: Int) = ByteArrayOutputStream().also { out ->
    val pdf = PdfDocument()
    val ink = Paint().apply {
        color = Color.BLACK
        textSize = 40f
    }
    for (number in 1..pages) {
        val page = pdf.startPage(PdfDocument.PageInfo.Builder(595, 842, number).create())
        page.canvas.drawText("This is page $number", 60f, 120f, ink)
        pdf.finishPage(page)
    }
    pdf.writeTo(out)
    pdf.close()
}.toByteArray()

fun zip(vararg files: Pair<String, ByteArray>): ByteArray = ByteArrayOutputStream().also { out ->
    ZipOutputStream(out).use { zip ->
        for ((name, bytes) in files) {
            zip.putNextEntry(ZipEntry(name))
            zip.write(bytes)
        }
    }
}.toByteArray()

/** The least that Word itself opens. */
fun letter(text: String): ByteArray {
    val open = "http://schemas.openxmlformats.org"
    val word = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    fun xml(text: String) = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>$text""".toByteArray()
    return zip(
        "[Content_Types].xml" to xml(
            """<Types xmlns="$open/package/2006/content-types"><Default Extension="rels" """ +
                """ContentType="application/vnd.openxmlformats-package.relationships+xml"/>""" +
                """<Override PartName="/word/document.xml" ContentType="$word"/></Types>"""
        ),
        "_rels/.rels" to xml(
            """<Relationships xmlns="$open/package/2006/relationships"><Relationship Id="r1" """ +
                """Type="$open/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>""" +
                "</Relationships>"
        ),
        "word/document.xml" to xml(
            """<w:document xmlns:w="$open/wordprocessingml/2006/main"><w:body><w:p><w:r>""" +
                "<w:t>$text</w:t></w:r></w:p></w:body></w:document>"
        )
    )
}
