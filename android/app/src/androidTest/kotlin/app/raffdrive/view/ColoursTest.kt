package app.raffdrive.view

import app.raffdrive.ui.Hue
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** On a phone, because the library needs a newer Java than the one that builds the app. */
class ColoursTest {
    @Test fun aRemarkOverTwoLinesHasItsColourInBoth() {
        val lines = listOf("val a = 1 /* one", "two */ val b = 2", "")
        val now = coloured(lines, "kt", Hue.Blue.dark)!!
        assertEquals(lines, now.map { it.text })
        assertTrue(now[0].spanStyles.any { it.end == lines[0].length })
        assertTrue(now[1].spanStyles.any { it.start == 0 })
        assertNull(coloured(lines, "txt", Hue.Blue.dark))
        assertNull("too long for a phone", coloured(List(20_000) { "val a = 1" }, "kt", Hue.Blue.dark))
    }
}
