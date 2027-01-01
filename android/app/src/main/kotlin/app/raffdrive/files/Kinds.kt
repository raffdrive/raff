package app.raffdrive.files

import android.webkit.MimeTypeMap
import app.raffdrive.api.models.FileKind
import app.raffdrive.store.Entry

/** Decides the icon of a file and how it opens. The same as `kinds.ts` on the website. */
enum class Kind { Pdf, Doc, Sheet, Picture, Video, Sound, Text, Zip, Other }

private val endings = mapOf(
    Kind.Pdf to "pdf",
    Kind.Doc to "doc docx docm odt rtf pages ppt pptx pptm odp key epub",
    Kind.Sheet to "xls xlsx xlsm xlsb ods csv tsv numbers",
    Kind.Picture to "jpg jpeg png gif webp avif svg bmp ico heic heif tif tiff raw dng cr2 nef arw psd",
    Kind.Video to "mp4 m4v mov webm mkv avi divx wmv mpg mpeg vob m2ts mts 3gp 3g2 flv f4v mxf ogv",
    Kind.Sound to "mp3 m4a aac wav flac ogg opus oga wma mka ac3 dts amr aif aiff caf ape wv",
    Kind.Text to "txt md markdown log json xml yml yaml toml ini conf env sh bat ps1 sql html htm css js mjs ts " +
        "tsx jsx svelte vue py rb rs go java kt swift c h cpp hpp cs php lua srt vtt",
    Kind.Zip to "zip cbz tar gz tgz bz2 xz zst 7z rar iso dmg apk jar deb rpm"
).mapValues { (_, all) -> all.split(" ").toSet() }

private val kinds = endings.flatMap { (kind, all) -> all.map { it to kind } }.toMap()

/** With these endings, the name says it better than the bytes: a table can be only text or a zip. */
private val better = mapOf(
    Kind.Text to setOf("csv", "tsv", "svg", "rtf"),
    Kind.Zip to endings.getValue(Kind.Doc) + endings.getValue(Kind.Sheet),
    Kind.Doc to endings.getValue(Kind.Sheet),
    Kind.Video to endings.getValue(Kind.Sound),
    Kind.Sound to endings.getValue(Kind.Video)
)

private val seen = mapOf(
    FileKind.pdf to Kind.Pdf,
    FileKind.doc to Kind.Doc,
    FileKind.sheet to Kind.Sheet,
    FileKind.picture to Kind.Picture,
    FileKind.video to Kind.Video,
    FileKind.sound to Kind.Sound,
    FileKind.text to Kind.Text,
    FileKind.zip to Kind.Zip
)

/** "Boat.JPG" is "Boat" and ".JPG". What begins with a dot has no ending. */
fun split(name: String): Pair<String, String> {
    val dot = name.lastIndexOf('.')
    return if (dot > 0 && name.length - dot <= 10) name.take(dot) to name.substring(dot) else name to ""
}

fun endingOf(name: String) = split(name).second.drop(1).lowercase()

fun kindOf(name: String, fileKind: FileKind?): Kind {
    val inside = seen[fileKind]
    val ending = endingOf(name)
    val isBetter = inside == null || better[inside]?.contains(ending) == true
    return if (isBetter) kinds[ending] ?: inside ?: Kind.Other else inside
}

val Entry.what: Kind get() = kindOf(name, kind)

/** As small as an icon, a page is only white. */
val Entry.isPage get() = what in setOf(Kind.Pdf, Kind.Doc, Kind.Sheet)

/** Something that can be read, and so be about the same as another one. */
val Entry.hasWords get() = !isFolder && (isPage || what == Kind.Text)

private val readByServer = setOf("doc", "docx", "docm", "odt", "rtf", "ppt", "pptx", "pptm", "odp")

/** What the server can make a PDF of. */
val Entry.isOffice get() = what == Kind.Doc && endingOf(name) in readByServer

/** Apple keeps its tables to itself. */
val Entry.isTable get() = what == Kind.Sheet && endingOf(name) != "numbers"

private val closed = setOf("tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "iso", "dmg", "deb", "rpm")

/** What can be opened like a folder, whatever its name is. The other kinds of archives cannot. */
val Entry.isZip get() = !isFolder && what == Kind.Zip && endingOf(name) !in closed

/** The same, if only the name is known. */
fun isZip(name: String) = kindOf(name, null) == Kind.Zip && endingOf(name) !in closed

val Entry.isMarkdown get() = endingOf(name) in setOf("md", "markdown", "mdx")

/** What other apps call this kind of file. */
fun typeOf(name: String): String =
    MimeTypeMap.getSingleton().getMimeTypeFromExtension(endingOf(name)) ?: "application/octet-stream"
