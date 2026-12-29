package app.raffdrive.files

import app.raffdrive.view.Marks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WantedTest {
    @Test fun aSearchIsTheSameAsOnTheWebsite() {
        val boats = Wanted("boat & sea", mapOf("type" to "pdf", "date" to "2026-03-14..2026-03-20"))
        assertEquals("text=boat%20%26%20sea&type=pdf&date=2026-03-14..2026-03-20", boats.address())
        assertEquals(boats, Wanted.of(boats.address()))
        assertEquals("a plus is a space there", Wanted("boat sea"), Wanted.of("text=boat+sea&saved=1"))
    }

    @Test fun onlyAFolderIsNoSearchYet() {
        assertFalse(Wanted(filters = mapOf("in" to "a")).isAsked)
        assertTrue(Wanted("b", mapOf("in" to "a")).isAsked)
        assertTrue(Wanted(filters = mapOf("in" to "a", "type" to "pdf")).isAsked)
    }

    @Test fun theWordsAreMarkedWhereverTheyAre() {
        val marks = Marks(listOf("Harbour", "harbour", "a+b"), null)
        assertEquals(listOf("harbour", "a+b"), marks.words)
        assertTrue(marks.isIn("The HARBOUR opens"))
        assertTrue(marks.isIn("is a+b"))
        assertFalse(marks.isIn("aab"))
    }
}
