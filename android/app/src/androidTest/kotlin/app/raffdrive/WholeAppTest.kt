package app.raffdrive

import android.app.NotificationManager
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Rect
import androidx.core.graphics.ColorUtils
import androidx.core.net.toUri
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import androidx.work.WorkInfo
import androidx.work.WorkManager
import app.raffdrive.api.models.MyPush
import app.raffdrive.going.LaterWork
import app.raffdrive.net.json
import app.raffdrive.photos.Held
import app.raffdrive.photos.PhotoChoice
import app.raffdrive.photos.removePhotos
import app.raffdrive.photos.takePhoto
import app.raffdrive.store.Setting
import app.raffdrive.ui.Theme
import app.raffdrive.uploads.SendWork
import java.io.File
import java.util.regex.Pattern
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.Timeout
import org.unifiedpush.android.connector.data.PublicKeySet
import org.unifiedpush.android.connector.data.PushEndpoint

/** The app like a person uses it, with a real Raff behind it. */
class WholeAppTest {
    @get:Rule val most: Timeout = Timeout.seconds(150)
    private val phone = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val server = Server(context.raff)

    @Before fun start() {
        server.logIn()
        phone.executeShellCommand("cmd statusbar collapse")
        // The phone explains once how to leave the whole screen, and that is in the way.
        phone.executeShellCommand("settings put secure immersive_mode_confirmations confirmed")
        context.startActivity(
            Intent(context, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK
            )
        )
    }

    @After fun stop() {
        runBlocking { context.raff.choices.change { it.copy(theme = Theme.System) } }
        server.clean()
    }

    private fun see(what: BySelector): UiObject2 = phone.wait(Until.findObject(what), 12_000) ?: run {
        phone.takeScreenshot(File(context.externalCacheDir, "failed.png"))
        phone.dumpWindowHierarchy(File(context.externalCacheDir, "failed.xml"))
        error("not there: $what")
    }

    /** A list can move just when somebody wants to press it. Then it is there again a moment later. */
    private fun press(what: BySelector, act: UiObject2.() -> Unit = { click() }): Unit = try {
        see(what).act()
    } catch (_: StaleObjectException) {
        see(what).act()
    }

    private fun press(text: String) = press(By.text(text))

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
        says("Keep")

        val middle = phone.displayWidth / 2 to phone.displayHeight / 2
        // The first time, the picture itself may still be on its way.
        repeat(2) {
            press(By.desc("1 red.jpg")) { pinchOpen(0.5f) }
            phone.waitForIdle()
        }
        // It is bigger now, so the finger moves the picture and not to the next file.
        phone.swipe(middle.first + 200, middle.second, middle.first - 100, middle.second, 20)
        see(By.text("1 red.jpg"))
        // Fingers that start on the bars do not reach the picture. And once is not always enough.
        repeat(3) {
            press(By.desc("1 red.jpg")) {
                setGestureMarginPercentage(0.25f)
                pinchClose(0.9f)
            }
            phone.waitForIdle()
        }
        next("2 blue.jpg")
        next("3 paper.pdf")
        says("Page 1 of 7")

        val page = see(By.desc("Page 1 of 7"))
        val before = page.visibleBounds.width()
        page.pinchOpen(0.3f)
        phone.waitForIdle()
        assertTrue(see(By.desc("Page 1 of 7")).visibleBounds.width() >= before)
        repeat(6) { phone.swipe(middle.first, middle.second + 500, middle.first + 60, middle.second - 500, 8) }
        says("Page [2-7] of 7")
        repeat(2) {
            press(By.desc(Pattern.compile("Page [2-7] of 7"))) {
                setGestureMarginPercentage(0.25f)
                pinchClose(0.9f)
            }
            phone.waitForIdle()
        }
        next("4 broken.pdf")
        says("may be damaged")
        next("5 words.txt")
        see(By.text("These are only words."))
        phone.pressBack()
        see(By.text("5 words.txt"))
        see(By.text(name))
    }

    /** Every text stands out from what is behind it, light and dark. */
    @Test fun everythingCanBeReadInBothThemes() {
        val name = own("Read")
        val folder = server.folder(name)
        val code = "// A remark\nconst rent = 950;\nsay(\"rent\", rent);\n"
        server.file(folder, "1 words.txt", "These are only words.".toByteArray())
        server.file(folder, "2 code.ts", code.toByteArray())
        server.file(folder, "3 list.md", "# Packing\n\nFor *all* of us.\n\n```ts\n$code```\n\n> Later\n".toByteArray())
        server.file(folder, "4 guide.mdx", "# Guide\n\nFirst this.\n".toByteArray())
        server.file(folder, "5 data.json", "{\n  \"rent\": 950\n}\n".toByteArray())
        server.file(folder, "6 budget.csv", "What,Price\nTent,120\n".toByteArray())
        server.file(folder, "7 trip.zip", zip("first.txt" to "Only words".toByteArray()))
        for (theme in listOf(Theme.Dark, Theme.Light)) {
            runBlocking { context.raff.choices.change { it.copy(theme = theme) } }
            canBeRead("My files, $theme")
            press(name)
            press("1 words.txt")
            see(By.text("These are only words."))
            canBeRead("words, $theme")
            next("2 code.ts")
            says("const rent")
            canBeRead("code, $theme")
            next("3 list.md")
            see(By.text("Packing"))
            canBeRead("Markdown, $theme")
            next("4 guide.mdx")
            see(By.text("Guide"))
            canBeRead("MDX, $theme")
            next("5 data.json")
            says("950")
            canBeRead("JSON, $theme")
            next("6 budget.csv")
            see(By.text("Tent"))
            canBeRead("a table, $theme")
            phone.pressBack()
            see(By.text("6 budget.csv"))
            canBeRead("a folder, $theme")
            press("7 trip.zip")
            see(By.text("first.txt"))
            canBeRead("a zip, $theme")
            phone.pressBack()
            see(By.text("6 budget.csv"))
            phone.pressBack()
            see(By.text(name))
            press("More")
            see(By.text("Admin"))
            canBeRead("More, $theme")
            press("Admin")
            see(By.desc("Invite"))
            canBeRead("Admin, $theme")
            press("Server")
            see(By.text("Server address"))
            see(By.text("http://share.example.com"))
            canBeRead("Server, $theme")
            phone.pressBack()
            press("Files")
            see(By.text(name))
        }
    }

    /** Beside its letters, the box of a text mostly shows what is behind them. The edge of a letter is never quite its colour. */
    private fun canBeRead(where: String) {
        // Something new comes in softly, and after the start the first picture is still over it.
        val end = System.currentTimeMillis() + 5_000
        var bad = unreadable()
        while (bad.isNotEmpty() && System.currentTimeMillis() < end) {
            Thread.sleep(300)
            bad = unreadable()
        }
        assertEquals(where, emptyList<String>(), bad)
    }

    private fun unreadable(): List<String> {
        phone.waitForIdle()
        val screen = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
            .copy(Bitmap.Config.ARGB_8888, false)
        return phone.findObjects(
            By.text(Pattern.compile("(?s).*\\w.*")).pkg(context.packageName)
        ).mapNotNull { one ->
            val (text, box) = try {
                if (!one.isEnabled) return@mapNotNull null
                one.text to one.visibleBounds
            } catch (_: StaleObjectException) {
                return@mapNotNull null
            }
            if (!box.intersect(0, 0, screen.width, screen.height) || box.width() < 8 || box.height() < 8) {
                return@mapNotNull null
            }
            val dots = IntArray(box.width() * box.height())
            screen.getPixels(dots, 0, box.width(), box.left, box.top, box.width(), box.height())
            val behind = dots.toList().groupingBy { it }.eachCount().maxBy { it.value }.key
            val contrast = dots.distinct().maxOf { ColorUtils.calculateContrast(it, behind) }
            "$text: %.1f".format(contrast).takeIf { contrast < 4 }
        }
    }

    @Test fun looksIntoZipsTablesAndLetters() {
        val name = own("Zip")
        val folder = server.folder(name)
        val inside = zip(
            "Notes/list.md" to "# Packing\n\n- [x] Tent\n- [ ] Lamp\n".toByteArray(),
            "Notes/plan.txt" to "Friday at nine".toByteArray(),
            "first.txt" to "Only words".toByteArray()
        )
        server.file(folder, "Trip.zip", inside)
        server.file(folder, "budget.csv", "What,Price\nTent,120\nLamp,15\n".toByteArray())
        server.file(folder, "letter.docx", letter("Dear neighbours"))
        press(name)

        press("budget.csv")
        see(By.text("What"))
        press("120")
        phone.pressBack()
        press("letter.docx")
        see(By.desc("Page 1 of 1"))
        phone.pressBack()

        press("Trip.zip")
        see(By.text("first.txt"))
        press("Notes")
        press("list.md")
        see(By.text("Packing"))
        see(By.text("Lamp"))
        next("plan.txt")
        see(By.text("Friday at nine"))
        press("Download")
        see(By.desc("1 file downloaded"))
        press(By.desc("Close"))
        phone.pressBack()
        phone.pressBack()
        press("Unpack")
        press("Open")
        see(By.text("Trip"))
        press("first.txt")
        see(By.text("Only words"))
        repeat(3) { phone.pressBack() }
        see(By.text("letter.docx"))
        see(By.text("Trip"))
    }

    @Test fun searchesInAFolderAndSavesIt() {
        val name = own("Search")
        val folder = server.folder(name)
        val lines = List(300) { "Line $it is about something else." }
        server.file(folder, "Long.txt", (lines + "Here the quay opens." + lines).joinToString("\n").toByteArray())
        server.file(folder, "Quay.pdf", pdf(2))
        server.file(folder, "Quay.txt", "Nothing".toByteArray())
        press(name)
        press(By.desc("Search files"))
        see(By.desc("Search in $name"))
        phone.executeShellCommand("input text quay%spdf")
        press("PDFs")
        see(By.text("Quay.pdf"))
        assertTrue(phone.wait(Until.gone(By.text("Quay.txt")), 5000))
        press(By.desc("Remove the filter “PDFs”"))
        see(By.text("Quay.txt"))
        // What is inside takes a moment until the server read it.
        press("Long.txt")
        see(By.text("Here the quay opens."))
        phone.pressBack()

        press(By.desc("Save search"))
        press("Save")
        phone.wait(Until.gone(By.text("Cancel")), 5000)
        press(By.desc(Pattern.compile("More options for .*$name.*")))
        press("Rename")
        type("Quays")
        press("Rename")
        see(By.desc("More options for Quays"))
        // Another filter in it, and then it is kept with that one.
        press("Type")
        press("PDFs")
        press(By.desc("Save search"))
        press("Save changes to “Quays”")
        press(By.desc("More options for Quays"))
        press("Remove")
        see(By.text("Undo"))
        see(By.desc("Save search"))
    }

    @Test fun findsSimilarFiles() {
        val name = own("Similar")
        val folder = server.folder(name)
        val rent = "Lease agreement. The landlord lets the flat to the tenant. The rent is due on the first day."
        val miete = "Mietvertrag. Der Vermieter vermietet der Mieterin die Wohnung. Die Miete beträgt 780 Euro."
        server.file(folder, "$name road.txt", rent.toByteArray())
        server.file(folder, "$name Weber.txt", miete.toByteArray())
        press(name)
        press(By.desc("Search files"))
        phone.executeShellCommand("input text apartment%scontract")
        see(By.text("Similar"))
        see(By.text("Nothing with exactly these words"))
        see(By.text("$name Weber.txt"))
        press(By.desc("More options for $name road.txt"))
        press("Similar files")
        see(By.text("Similar to $name road.txt"))
        see(By.text("$name Weber.txt"))
        assertTrue(phone.wait(Until.gone(By.text("$name road.txt")), 5000))
    }

    @Test fun editsAPicture() {
        val name = own("Edit")
        server.file(server.folder(name), "boat.jpg", picture(Color.RED))
        press(name)
        press("boat.jpg")
        press("Edit")
        press("1200 × 900")
        press("600 × 450")
        press(By.desc("Rotate right"))
        press("450 × 600")
        press("450 × 600") // it is chosen already
        phone.waitForIdle()
        // The corner above, on the left, goes a bit to the middle.
        var all = Rect()
        press(By.desc("boat.jpg")) { all = visibleBounds }
        phone.drag(all.left + 4, all.top + 4, all.left + all.width() / 3, all.top + all.height() / 3, 20)
        press("Save")
        press("Undo")
        see(By.text("Edit"))
        phone.pressBack()
        more("boat.jpg")
        press("Versions")
        see(By.text("Current version"))
        see(By.text("Restore"))
        phone.pressBack()
        more("boat.jpg")
        press("Details")
        see(By.text("3 versions"))
        press("Activity")
        see(By.textStartsWith("New version"))
        see(By.text("Added"))
    }

    @Test fun theDetailsLeadToTheFolder() {
        val name = own("Where")
        val folder = server.folder(name)
        server.file(folder, "map.txt", "Here".toByteArray())
        server.file(folder, "other.txt", "There".toByteArray())
        press(name)
        press("map.txt")
        see(By.text("Here"))
        phone.pressBack()
        press("Recent")
        more("map.txt")
        press("Details")
        press(By.text(name).clickable(false).hasParent(By.clickable(true).hasDescendant(By.text("Location"))))
        // Only its folder has this one too.
        see(By.text("other.txt"))
        more("map.txt")
        press("Details")
        see(By.text("Location"))
    }

    @Test fun sharesWithEverybody() {
        val name = own("Share")
        server.file(server.folder(name), "plan.txt", "Our plan".toByteArray())
        press(name)
        more("plan.txt")
        press("Share")
        press("Create a link")
        see(By.text("Copy link"))
        press("Password")
        type("secret 123")
        press("Save")
        see(By.text("Set"))
        press("Expires")
        press("Cancel")
        press(By.desc("Close"))
        see(By.desc("Public"))
        more("plan.txt")
        press("Share")
        press("Remove link")
        see(By.text("Remove the public link?"))
        press("Remove link")
        see(By.text("Create a link"))
        press(By.desc("Close"))
        check(phone.wait(Until.gone(By.desc("Public")), 12_000))
    }

    /** What another app hands over can go everywhere that somebody may add something. */
    @Test fun uploadsIntoASharedDrive() {
        val name = own("Team")
        val folder = server.sharedDrive(name)
        val file = File(context.cacheDir, "from another app.txt").apply { writeText("Hello team") }
        see(By.text("My files"))
        runBlocking { context.raff.files.loadDrives() }
        context.raff.shared.value = listOf(file.toUri())
        see(By.text("Shared drives"))
        press(name)
        press("Upload here")
        see(By.text("My files"))
        press("Shared")
        press(name)
        see(By.text(file.name))
        assertEquals("Hello team", runBlocking { server.contentOf(server.idOf(folder, file.name)) })
    }

    @Test fun uploadsPhotosOnceSomebodySaysWhich() {
        val photos = context.raff.photos
        removePhotos(context)
        takePhoto(context, "raff-test-1.jpg", "DCIM/Camera", picture(Color.RED))
        takePhoto(context, "raff-test-2.jpg", "Pictures/Raff test", picture(Color.BLUE))
        var uploads = "Camera uploads"
        runBlocking { server.remove(uploads) }
        try {
            press("More")
            press("Photo upload")
            press("Upload photos automatically")
            see(By.text("Which photos should upload?"))
            press("Camera")
            see(By.text("Choose at least one album"))
            phone.pressBack()
            check(phone.wait(Until.gone(By.text("Start uploading")), 12_000))
            assertEquals("closing it changes nothing", false, photos.choice.value!!.isOn)

            press("Upload photos automatically")
            press("Camera")
            press("Raff test")
            press("Continue")
            see(By.text("Where should your photos go?"))

            // Straight into "My files" is mostly a mistake.
            press("Choose another folder")
            press("My files")
            press("Upload here")
            see(By.text("Upload straight into “My files”?"))
            press("Choose another folder")
            press(By.desc("Cancel"))
            assertEquals("nothing begins without a folder", false, photos.choice.value!!.isOn)

            press("Create “$uploads”")
            // Only a phone that may stop us asks.
            phone.wait(Until.findObject(By.text("Not now")), 3_000)?.click()
            says("1 uploaded")
            see(By.text("Raff test"))
            assertEquals(listOf("raff-test-2.jpg"), runBlocking { server.namesIn(uploads) })

            // With another name it is still the same folder, and nothing goes twice.
            uploads = "Raff test photos"
            runBlocking {
                server.rename("Camera uploads", uploads)
                takePhoto(context, "raff-test-3.jpg", "Pictures/Raff test", picture(Color.GREEN))
                photos.look()
            }
            see(By.text("2 uploaded"))
            see(By.text(uploads))
            val both = listOf("raff-test-2.jpg", "raff-test-3.jpg")
            assertEquals(both, runBlocking { server.namesIn(uploads).sorted() })
            assertEquals(false, runBlocking { server.has("Camera uploads") })

            // As if the phone had not let us look since yesterday.
            val held = Held(12, System.currentTimeMillis() - 86_400_000)
            runBlocking { context.raff.store.settings().set(Setting("photos held back", json.encodeToString(held))) }
            press("Why?")
            says("None of them is lost")
            press("Close")
            gone("Your phone stopped Raff")

            // A press shows how far it is. Only the switch turns it off, and it asks first.
            press("Upload photos automatically")
            see(By.text("All photos are uploaded"))
            phone.pressBack()
            gone("All photos are uploaded")
            val switch = By.checkable(true).hasChild(By.desc("Upload photos automatically"))
            press(switch)
            see(By.text("Stop uploading photos?"))
            press("Keep uploading")
            gone("Stop uploading photos?")
            assertEquals(true, photos.choice.value!!.isOn)

            // The same from the notification, wherever somebody is.
            press("Files")
            context.startActivity(SendWork.showPhotos(context).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            see(By.text("All photos are uploaded"))
            phone.pressBack()
            gone("All photos are uploaded")

            // It is gone, so somebody has to choose again.
            runBlocking {
                server.remove(uploads)
                takePhoto(context, "raff-test-4.jpg", "Pictures/Raff test", picture(Color.YELLOW))
                photos.look()
            }
            press("More")
            press("Choose a folder for your photos")
            press("Create “Camera uploads”")
            uploads = "Camera uploads"
            see(By.text("3 uploaded"))
            see(By.text(uploads))
            assertEquals(listOf("raff-test-4.jpg"), runBlocking { server.namesIn(uploads) })

            press(switch)
            press("Stop uploading")
            see(switch.checked(false))
            assertEquals(false, photos.choice.value!!.isOn)
        } finally {
            runBlocking {
                photos.change { PhotoChoice() }
                server.remove(uploads)
                server.remove("Camera uploads")
            }
            removePhotos(context)
        }
    }

    /** Away from home nothing moves, so nothing stays up there for hours either. */
    @Test fun sleepsWhileTheServerIsAway() = runBlocking {
        val folder = server.folder(own("Later"))
        val file = File(context.cacheDir, "later.txt").apply { writeText("Later") }
        val phoneWork = WorkManager.getInstance(context)
        val notes = context.getSystemService(NotificationManager::class.java)
        val uploads = context.raff.uploads
        see(By.text("My files"))
        try {
            server.lose(true)
            phone.pressHome()
            withTimeout(10_000) { while (context.raff.isSeen) delay(100) }
            uploads.addOwn(folder, file)
            withTimeout(20_000) {
                phoneWork.getWorkInfosForUniqueWorkFlow(LaterWork.NAME)
                    .first { all -> all.any { it.state == WorkInfo.State.ENQUEUED } }
                while (notes.activeNotifications.isNotEmpty()) delay(100)
            }
            assertEquals("it still waits", false, uploads.now.value.isOver)
        } finally {
            server.lose(false)
        }
        // Whoever opens the app does not wait for the next look.
        context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        withTimeout(20_000) { uploads.now.first { it.done == 1 } }
        assertEquals("Later", server.contentOf(server.idOf(folder, "later.txt")))
    }

    @Test fun putsFilesInOrder() {
        val name = own("Order")
        val folder = server.folder(name)
        for (file in listOf("one.txt", "two.txt", "three.txt")) server.file(folder, file, file.toByteArray())
        server.folder("Old", folder)
        press(name)

        more("one.txt")
        press("Rename")
        type("first.txt")
        press("Rename")
        see(By.text("first.txt"))
        more("first.txt")
        press("Add to starred")
        see(By.desc("Starred"))

        // A long press picks the first one, and then every press one more.
        press(By.text("two.txt")) { longClick() }
        press("three.txt")
        see(By.text("2 selected"))
        press(By.desc("Move"))
        press("Old")
        press("Move here")
        see(By.text("2 moved to Old"))
        press("Undo")
        press("three.txt")
        see(By.text("Keep"))
        phone.pressBack()
        gone("Keep")

        more("three.txt")
        press("Copy")
        press("Copy here")
        see(By.text("three (2).txt copied to $name"))
        see(By.text("three (2).txt"))
        press("Undo")
        gone("three (2).txt")

        more("three.txt")
        press("Move to bin")
        see(By.text("three.txt moved to the bin"))
        gone("three.txt")
        phone.pressBack()
        press("More")
        press("Recycle bin")
        press("three.txt")
        press("Restore")
        see(By.text("three.txt is back in its folder"))
        phone.pressBack()
        press("Files")
        press(name)
        see(By.text("three.txt"))
    }

    @Test fun savesAndKeepsFiles() {
        val name = own("Phone")
        val folder = server.folder(name)
        val inside = server.folder("Letters", folder)
        server.file(folder, "red.jpg", picture(Color.RED))
        server.file(inside, "one.txt", "Dear phone".toByteArray())
        press(name)

        more("red.jpg")
        press("Download")
        see(By.desc("1 file downloaded"))
        press(By.desc("Close"))

        // The same with the file open.
        press("red.jpg")
        press(By.desc("More options for red.jpg"))
        press("Download")
        see(By.desc("1 file downloaded"))
        press(By.desc("Close"))
        phone.pressBack()

        press(By.desc("More options for $name"))
        press("Keep on this device")
        see(By.desc("2 files downloaded"))
        press(By.desc("Close"))
        repeat(20) { if (phone.findObjects(By.desc("On this device")).size < 2) Thread.sleep(100) }
        check(phone.findObjects(By.desc("On this device")).size >= 2)

        server.lose(true)
        try {
            see(By.text("Offline"))
            press("Letters")
            press("one.txt")
            see(By.text("Dear phone"))
            phone.pressBack()
            phone.pressBack()
            press("red.jpg")
            see(By.desc("red.jpg"))
            check(!phone.wait(Until.hasObject(By.text("Try again")), 1_500))
            phone.pressBack()
        } finally {
            server.lose(false)
        }
        press("More")
        press("On this device")
        more(name)
        press("Remove from this device")
        see(By.text("Nothing is on this device yet"))
    }

    @Test fun hearsWhatIsNew() {
        val phone2 = own("Phone")
        server.logInElsewhere(phone2)
        press(By.desc(Pattern.compile("Notifications, .* new")))
        press("New login: $phone2")
        says("This device")
        phone.pressBack()
        see(By.text("New login: $phone2"))
        phone.pressBack()
        see(By.desc("Notifications"))

        // As if the push service brought it while the app is closed.
        val name = own("News")
        val folder = server.folder(name)
        server.file(folder, "red.jpg", picture(Color.RED))
        val on = Setting("push", "")
        val place = "https://push.example.com/$folder"
        val point = "BLn9b-VR0ca83knDNZ32dCHGyjJp-1riX9ZTN40MqV8K_LpQmLqxC_DoHvqvFXO_nGdAB4W9dogZb_sM-uV4JbY"
        runBlocking {
            context.raff.store.settings().set(on)
            context.raff.push.take(PushEndpoint(place, PublicKeySet(point, "A".repeat(22)), false)).join()
            assertEquals(place, context.raff.login.api.get<MyPush>("news/push").endpoint)
        }
        phone.pressHome()
        phone.wait(Until.gone(By.pkg(context.packageName)), 5000)
        context.raff.push.tell(
            """{"id":"$folder","kind":"shared","at":"2026-12-28T10:00:00Z","isFolder":true,"isSeen":false,""" +
                """"item":"$folder","name":"$name","by":"Ida","others":0}"""
        )
        phone.openNotification()
        press("Ida shared “$name” with you")
        see(By.text("red.jpg"))
        runBlocking { context.raff.store.settings().forget(on.name) }
    }

    @Test fun givesTags() {
        val name = own("Tags")
        val word = "Word $name"
        val folder = server.folder(name)
        for (file in listOf("one.txt", "two.txt")) server.file(folder, file, file.toByteArray())
        press(name)
        more("one.txt")
        press("Tags")
        type(word)
        press("Add “$word”")
        see(By.checked(true))
        press(By.desc("Close"))
        see(By.desc(word))
        phone.pressBack()

        press("More")
        press("Tags")
        press(word)
        see(By.text("one.txt"))
        gone("two.txt")
        press(By.desc("More options for $word"))
        press("Delete tag")
        see(By.text("Delete the tag $word?"))
        phone.findObjects(By.text("Delete tag")).maxBy { it.visibleCenter.y }.click()
        gone(word)
    }

    @Test fun showsWhatTakesTheSpace() {
        press(By.desc("Settings"))
        press("Storage")
        see(By.text("Older versions"))
        press("Folders")
        press("Recycle bin")
        see(By.textStartsWith("Things here are deleted forever"))
        phone.pressBack()
        see(By.text("Folders"))
    }

    @Test fun managesTheServer() {
        // Only a login of just now proves something.
        server.forget()
        server.logIn()
        val name = own("Nadia")
        val email = "${name.filter(Char::isDigit)}@example.com"
        val drive = own("Drive")
        server.sharedDrive(drive)
        press("More")
        press("Admin")
        press(By.desc("Invite"))
        see(By.text("Invite someone"))
        fill(name, email)
        press("Invite")
        see(By.text("Confirm it's you"))
        server.prove()
        // It goes on by itself, and is not asked again.
        see(By.text("Copy link"))
        press("Close")
        see(By.text(name))

        press("Groups")
        press(By.desc("New group"))
        fill("Friends of $name")
        press("Add")
        press("Friends of $name")
        type(email)
        press(By.text(name))
        see(By.desc("Remove $name"))
        press(By.desc("More options for Friends of $name"))
        press("Delete group")
        press("Delete group")
        gone("Friends of $name")

        press("Drives")
        see(By.text(drive))
        press("Server")
        see(By.text("Server address"))
        see(By.text("SSO"))
        // At the very end, the switches for all of Raff.
        repeat(3) { see(By.scrollable(true)).fling(Direction.DOWN) }
        says("only found by their name")
        turnOn(By.text("Text in scans and photos"))
        gone(By.textContains("only found by their name"))
        press("Text in scans and photos")
        says("only found by their name")
        // Its name also stands beside what it needs of the storage.
        val meaning = By.clickable(true).hasDescendant(By.text("Search by meaning"))
        press(meaning)
        says("only found by their words")
        turnOn(meaning)
        gone(By.textContains("only found by their words"))
    }

    /** It only asks first while files are waiting for it. */
    private fun turnOn(what: BySelector) {
        press(what)
        phone.wait(Until.findObject(By.text("Turn on")), 3_000)?.click()
    }

    /** The fields of the question that is open, from above. The ones behind it belong to another window. */
    private fun fill(vararg words: String) {
        words.forEachIndexed { index, word ->
            see(By.clazz("android.widget.EditText"))
            phone.findObjects(By.clazz("android.widget.EditText")).takeLast(words.size)[index].text = word
        }
    }

    @Test fun locksAndLogsOut() {
        press(By.desc("Settings"))
        see(By.text(server.email))
        press("Theme")
        press("Dark")
        see(By.text("Dark"))
        press("Theme")
        press("System")
        press("Colour")
        press("Green")
        see(By.text("Green"))
        press("Colour")
        press("Blue")
        phone.executeShellCommand("locksettings set-pin 1234")
        try {
            press("Lock with fingerprint")
            unlock()
            see(By.text("Lock with fingerprint"))
            context.raff.lock.isOpen = false
            unlock()
            // Back where they were.
            press("Lock with fingerprint")
            unlock()
            see(By.text("Lock with fingerprint"))
        } finally {
            phone.executeShellCommand("locksettings clear --old 1234")
        }
        press("Devices")
        says("This device")
        phone.pressBack()
        phone.pressBack()
        press(By.desc("Settings"))
        press("Log out")
        see(By.text("Log out on this device?"))
        phone.findObjects(By.text("Log out")).maxBy { it.visibleCenter.x }.click()
        see(By.text("Your Raff server"))
        server.forget()
    }

    @Test fun opensAFileBesideTheListOnATablet() {
        val name = own("Tablet")
        val folder = server.folder(name)
        for (file in listOf("one.txt", "two.txt")) server.file(folder, file, "Words of $file".toByteArray())
        try {
            phone.executeShellCommand("wm size 1600x2560")
            phone.executeShellCommand("wm density 280")
            press(name)
            press("one.txt")
            says("Words of one.txt")
            // The list is still there, and the next file opens from it.
            press("two.txt")
            says("Words of two.txt")
            press(By.desc("Full screen"))
            gone("one.txt")
            phone.pressBack()
            see(By.text("one.txt"))
            press(By.desc("Close"))
            check(phone.wait(Until.gone(By.desc("Full screen")), 12_000)) { "still open" }
        } finally {
            phone.executeShellCommand("wm density reset")
            phone.executeShellCommand("wm size reset")
        }
    }

    /** The phone itself asks for its code. */
    private fun unlock() {
        val us = By.pkg(context.packageName)
        check(phone.wait(Until.gone(us), 12_000)) { "nobody asked" }
        repeat(4) {
            // After a key was pressed, older phones start on "Cancel" and not in the field.
            phone.wait(Until.findObject(By.clazz("android.widget.EditText")), 2_000)?.click()
            phone.waitForIdle()
            phone.executeShellCommand("input text 1234")
            phone.pressEnter()
            if (phone.wait(Until.hasObject(us), 3_000)) return
        }
        error("the code did not help")
    }

    private fun type(words: String) = press(By.clazz("android.widget.EditText")) { text = words }

    private fun more(name: String) = press(By.desc("More options for $name"))

    private fun gone(name: String) = gone(By.text(name))

    private fun gone(what: BySelector) = check(phone.wait(Until.gone(what), 12_000)) { "still there: $what" }

    /** On a busy computer, a finger can be so slow that it is none. */
    private fun next(name: String) {
        val (wide, high) = phone.displayWidth to phone.displayHeight
        repeat(3) {
            phone.swipe(wide * 9 / 10, high / 2, wide / 10, high / 2, 12)
            // Too early, and the next finger would go one file too far.
            if (phone.wait(Until.hasObject(By.text(name)), 10_000)) return
        }
        see(By.text(name))
    }
}
