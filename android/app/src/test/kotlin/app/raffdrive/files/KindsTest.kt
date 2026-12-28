package app.raffdrive.files

import app.raffdrive.api.models.FileKind
import app.raffdrive.api.models.Level
import app.raffdrive.store.Entry
import org.junit.Assert.assertEquals
import org.junit.Test

class KindsTest {
    @Test fun `what is in a file says more than its name`() {
        assertEquals(Kind.Picture, kindOf("Letter.pdf", FileKind.picture))
        assertEquals(Kind.Pdf, kindOf("no ending", FileKind.pdf))
    }

    @Test fun `but not for a table that is only text, or a letter that is a zip`() {
        assertEquals(Kind.Sheet, kindOf("Budget.CSV", FileKind.text))
        assertEquals(Kind.Doc, kindOf("Quote.docx", FileKind.zip))
        assertEquals(Kind.Sound, kindOf("Song.ogg", FileKind.video))
    }

    @Test fun `without anybody who looked inside, the name has to do`() {
        assertEquals(Kind.Video, kindOf("Birthday.mp4", null))
        assertEquals(Kind.Other, kindOf(".gitignore", null))
        assertEquals("tar" to "", split("tar"))
        assertEquals("Boat" to ".JPG", split("Boat.JPG"))
    }

    @Test fun `only what the server can read opens in the app`() {
        fun entry(name: String, kind: FileKind? = null) = Entry(
            "id", name, "", false, "top", "d", Level.view, 10, 0, null, "1", kind, null,
            hasSmall = false, hasLarge = false, hasLink = false, isStarred = false, sharedWith = 0
        )
        assertEquals(listOf(true, true, false), listOf("a.docx", "a.pptx", "a.odt").map { entry(it).isOffice })
        assertEquals(listOf(true, true, false), listOf("a.xlsx", "a.csv", "a.docx").map { entry(it).isTable })
        assertEquals(listOf(true, true, false), listOf("a.zip", "a.cbz", "a.rar").map { entry(it, FileKind.zip).isZip })
        assertEquals(listOf(true, false), listOf("Read me.MD", "a.txt").map { entry(it).isMarkdown })
    }
}
