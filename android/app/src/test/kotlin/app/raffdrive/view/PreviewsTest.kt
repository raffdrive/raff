package app.raffdrive.view

import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import app.raffdrive.api.models.TableColumn
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PreviewsTest {
    @Test fun `columns have the letters of every table program`() {
        val some = listOf(0, 25, 26, 51, 52, 701, 702, 16_383)
        assertEquals(listOf("A", "Z", "AA", "AZ", "BA", "ZZ", "AAA", "XFD"), some.map(::lettersOf))
    }

    @Test fun `a long text does not take all the room, and nothing gets too wide to draw`() {
        val columns = listOf(1, 10, 5_000).map { TableColumn(isNumber = false, width = it) }
        assertEquals(listOf(0, 104, 284, 764), placesOf(columns, 400.dp, Density(2f)))
        val many = List(16_000) { columns.last() }
        assertTrue(placesOf(many, 400.dp, Density(4f)).last() < 200_000)
    }
}
