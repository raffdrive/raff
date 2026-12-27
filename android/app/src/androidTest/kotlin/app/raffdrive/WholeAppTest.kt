package app.raffdrive

import android.content.Intent
import android.graphics.Color
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import java.io.File
import java.util.regex.Pattern
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout

/** The app like a person uses it, with a real Raff behind it. */
class WholeAppTest {
    @get:Rule val most: Timeout = Timeout.seconds(150)
    private val phone = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val server = Server(context.raff)

    @Before fun start() {
        server.logIn()
        phone.executeShellCommand("cmd statusbar collapse")
        context.startActivity(
            Intent(context, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK
            )
        )
    }

    @After fun stop() = server.clean()

    private fun see(what: BySelector): UiObject2 = phone.wait(Until.findObject(what), 12_000) ?: run {
        phone.takeScreenshot(File(context.externalCacheDir, "failed.png"))
        error("not there: $what")
    }

    private fun press(text: String) = see(By.text(text)).click()

    private fun says(text: String) = see(By.text(Pattern.compile(".*$text.*")))

    @Test fun goesThroughAllKindsOfFiles() {
        val name = own("Viewer")
        val folder = server.folder(name)
        server.file(folder, "1 red.jpg", picture(Color.RED))
        server.file(folder, "2 blue.jpg", picture(Color.BLUE))
        server.file(folder, "3 paper.pdf", pdf(7))
        server.file(folder, "4 broken.pdf", "%PDF-1.7 nothing".toByteArray())
        server.file(folder, "5 words.txt", "These are only words.".toByteArray())
        press(name)
        press("1 red.jpg")
        says("Open in another app")

        val middle = phone.displayWidth / 2 to phone.displayHeight / 2
        fun photo() = see(By.desc("1 red.jpg"))
        photo().pinchOpen(0.8f)
        // It is bigger now, so the finger moves the picture and not to the next file.
        phone.swipe(middle.first + 200, middle.second, middle.first - 100, middle.second, 20)
        see(By.text("1 red.jpg"))
        photo().pinchClose(0.9f)
        phone.waitForIdle()
        next()
        see(By.text("2 blue.jpg"))
        next()
        says("Page 1 of 7")

        val page = see(By.desc("Page 1 of 7"))
        val before = page.visibleBounds.width()
        page.pinchOpen(0.6f)
        phone.waitForIdle()
        assertTrue(see(By.desc("Page 1 of 7")).visibleBounds.width() >= before)
        repeat(3) { phone.swipe(middle.first, middle.second + 500, middle.first + 60, middle.second - 500, 8) }
        says("Page [2-7] of 7")
        see(By.desc(Pattern.compile("Page [2-7] of 7"))).pinchClose(0.9f)
        phone.waitForIdle()
        next()
        says("may be damaged")
        next()
        see(By.text("These are only words."))
        phone.pressBack()
        see(By.text("5 words.txt"))
        see(By.text(name))
    }

    @Test fun editsAPicture() {
        val name = own("Edit")
        server.file(server.folder(name), "boat.jpg", picture(Color.RED))
        press(name)
        press("boat.jpg")
        press("Edit")
        press("1200 × 900")
        press("600 × 450")
        see(By.desc("Rotate right")).click()
        press("450 × 600")
        press("450 × 600") // it is chosen already
        phone.waitForIdle()
        // The corner above, on the left, goes a bit to the middle.
        val all = see(By.desc("boat.jpg")).visibleBounds
        phone.drag(all.left + 4, all.top + 4, all.left + all.width() / 3, all.top + all.height() / 3, 20)
        press("Save")
        press("Undo")
        see(By.text("Edit"))
        phone.pressBack()
        see(By.text(name))
    }

    private fun next() {
        val (wide, high) = phone.displayWidth to phone.displayHeight
        phone.swipe(wide * 9 / 10, high / 2, wide / 10, high / 2, 12)
        phone.waitForIdle()
    }
}
