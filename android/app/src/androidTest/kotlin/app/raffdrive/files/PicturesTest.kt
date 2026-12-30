package app.raffdrive.files

import android.graphics.Bitmap
import android.graphics.Color.BLUE
import android.graphics.Color.RED
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.ColorPainter
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import coil3.compose.AsyncImage
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class PicturesTest {
    @get:Rule val screen = createComposeRule()

    @Test fun aPageShowsItsTopAlsoTheFirstTime() {
        val page = Bitmap.createBitmap(100, 400, Bitmap.Config.ARGB_8888)
        for (y in 0 until 400) for (x in 0 until 100) page.setPixel(x, y, if (y < 100) RED else BLUE)
        val loader = pictureLoader(InstrumentationRegistry.getInstrumentation().targetContext, OkHttpClient())
        var isThere = false
        screen.setContent {
            AsyncImage(
                page,
                null,
                loader,
                Modifier.size(100.dp).testTag("page"),
                placeholder = ColorPainter(Color.Gray),
                onSuccess = { isThere = true },
                alignment = Alignment.TopCenter,
                contentScale = ContentScale.Crop
            )
        }
        screen.waitUntil(5_000) { isThere }
        screen.mainClock.advanceTimeBy(1_000)
        val shown = screen.onNodeWithTag("page").captureToImage().toPixelMap()
        assertEquals(Color.Red, shown[shown.width / 2, shown.height / 2])
    }
}
