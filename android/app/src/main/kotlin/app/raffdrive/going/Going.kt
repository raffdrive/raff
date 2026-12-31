package app.raffdrive.going

import android.content.res.Resources
import app.raffdrive.R
import app.raffdrive.ui.Words
import kotlin.math.max
import kotlin.math.min

/** What there is to say about files that are on their way, to the server or from it. */
data class Going(
    val all: Int = 0,
    val done: Int = 0,
    val same: Int = 0,
    val skipped: Int = 0,
    val failed: Int = 0,
    /** So many of them are where other apps find them. */
    val saved: Int = 0,
    /** These have the name of something that is there. Somebody has to say what happens. */
    val taken: Int = 0,
    val takenNames: List<String> = emptyList(),
    /** So many folders are there now. */
    val folders: Int = 0,
    val bytes: Long = 0,
    val arrived: Long = 0,
    /** Bytes in a second. */
    val speed: Long? = null,
    val secondsLeft: Long? = null,
    /** So many files were found, and there may be more. */
    val reading: Int? = null,
    /** The folders that somebody chose for them, as long as the app is open. */
    val to: Set<String> = emptySet(),
    val isPaused: Boolean = false,
    /** The server does not answer. It goes on by itself. */
    val isWaiting: Boolean = false,
    /** There is no room left on this phone, not even to write down how far it is. */
    val isFull: Boolean = false
) {
    val isShown get() = all + folders > 0 || reading != null
    val finished get() = done + same + skipped + failed

    /** Everything is done, and only the last sentence is still there. */
    val isOver get() = isShown && reading == null && finished >= all

    /** All of them are where they should be, and there is nothing else to say. */
    val isWhole get() = isOver && failed + same + skipped == 0

    /** From 0 to 1. How long it takes goes by the bytes, and a little for every file, however small. */
    val part: Float
        get() {
            val cost = bytes + (all - failed) * PER_FILE
            return if (cost <= 0) 1f else ((arrived + (finished - failed) * PER_FILE).toFloat() / cost).coerceIn(0f, 1f)
        }

    companion object {
        const val PER_FILE = 20_000L
    }
}

/** How much, how fast and how long, or why it stands still. */
fun Resources.more(now: Going, words: Words): String {
    fun some(plural: Int, count: Int) = getQuantityString(plural, count, count)

    fun list(vararg parts: String?) = words.line(parts.filterNotNull(), ", ")
    val size = getString(R.string.upload_size, words.size(now.arrived), words.size(now.bytes))
    return when {
        now.isOver -> list(
            now.same.takeIf { it in 1..<now.all }?.let { some(R.plurals.upload_same, it) },
            now.skipped.takeIf { it > 0 }?.let { some(R.plurals.upload_skipped, it) }
        )

        now.reading != null -> ""

        now.isFull -> getString(R.string.phone_full)

        now.isPaused -> list(getString(R.string.upload_paused), size)

        now.isWaiting -> list(getString(R.string.upload_offline), size)

        else -> list(
            size,
            now.speed?.let { getString(R.string.upload_speed, words.size(it)) },
            now.secondsLeft?.let { getString(R.string.upload_left, words.roughly(it)) }
        )
    }
}

/** Finds out how fast it is and how long it still takes. Somebody has to ask it once a second. */
class Meter(private var moved: Long, private var finished: Int) {
    private var speed = 0.0
    private var perSecond = 0.0

    // The first second only fills the memory of the phone, and says nothing about the connection.
    private var seconds = -1

    /** `moved` counts every byte that ever went through. */
    fun look(now: Going, moved: Long): Going {
        val bytes = moved - this.moved
        val files = max(0, now.finished - finished)
        this.moved = moved
        finished = now.finished
        if (now.isWaiting) return now.copy(speed = null, secondsLeft = null)
        seconds += 1
        if (seconds == 0) return now
        val weight = 1.0 / min(seconds, 10)
        speed += (bytes - speed) * weight
        perSecond += (bytes + files * Going.PER_FILE - perSecond) * weight
        if (seconds < 3) return now
        val left = now.bytes - now.arrived + (now.all - now.finished) * Going.PER_FILE
        val time = if (perSecond > 0) (left / perSecond).toLong() else null
        return now.copy(speed = speed.toLong(), secondsLeft = time?.takeIf { it < LONGEST })
    }

    private companion object {
        const val LONGEST = 30 * 86_400
    }
}
