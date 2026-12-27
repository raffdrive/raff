@file:OptIn(UnstableApi::class)

package app.raffdrive.view

import android.content.Context
import android.net.Uri
import androidx.annotation.OptIn
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.net.toUri
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.TimestampAdjuster
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.mp4.FragmentedMp4Extractor
import androidx.media3.extractor.text.DefaultSubtitleParserFactory
import app.raffdrive.api.models.ApiError
import app.raffdrive.net.Refused
import app.raffdrive.net.json
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

/** Everything that the server sends is one second later than it was. */
private const val LATER = 1000L

/**
 * Plays a film or a song as it is, if this phone can. If not, the server converts it while somebody
 * watches. That comes as one stream that begins where somebody wants it, and nobody can jump in it:
 * another moment is another stream.
 */
@Stable
class Film(
    private val context: Context,
    http: OkHttpClient,
    /** Its address on the server, or where it is on this phone. */
    private val original: Uri,
    /** From this second on, converted. With `all`, also what most phones know. */
    private val converted: (from: Double, all: Boolean) -> HttpUrl,
    private val isVideo: Boolean,
    private val scope: CoroutineScope,
    private val fail: (IOException, at: Long) -> Unit
) : Player.Listener {
    private enum class Way { AsItIs, Packed, Converted }

    @Volatile private var way = Way.AsItIs
    private var from = 0L
    private var shift = TimestampAdjuster(0)
    private var tries = 0

    /** All in milliseconds. */
    var at by mutableLongStateOf(0)
        private set
    var length by mutableLongStateOf(0)
        private set
    var ready by mutableLongStateOf(0)
        private set
    var isPlaying by mutableStateOf(false)
        private set
    var isWaiting by mutableStateOf(true)
        private set
    var hasEnded by mutableStateOf(false)
        private set
    var isLost by mutableStateOf(false)
        private set
    var speed by mutableFloatStateOf(1f)
        private set
    val isConverted get() = way != Way.AsItIs

    private val connection = OkHttpDataSource.Factory(
        http.newBuilder().addInterceptor { chain ->
            // Converting may take a while before it begins. Silence at any other time means a lost connection.
            val patience = if (way == Way.AsItIs) 10 else 60
            chain.withReadTimeout(patience, TimeUnit.SECONDS).proceed(chain.request()).also { answer ->
                val seconds = answer.header("raff-seconds")?.toDoubleOrNull() ?: 0.0
                if (seconds > 0) scope.launch { length = (seconds * 1000).toLong() }
            }
        }.build()
    )

    val player: ExoPlayer = ExoPlayer.Builder(context, MediaSource.Factory.UNSUPPORTED)
        .setAudioAttributes(
            AudioAttributes.Builder().setUsage(C.USAGE_MEDIA)
                .setContentType(if (isVideo) C.AUDIO_CONTENT_TYPE_MOVIE else C.AUDIO_CONTENT_TYPE_MUSIC).build(),
            true
        )
        .setHandleAudioBecomingNoisy(true)
        .build().also { it.addListener(this) }

    fun begin(at: Long) {
        begin(Way.AsItIs, at)
        player.play()
    }

    private fun begin(way: Way, from: Long) {
        this.way = way
        this.from = from
        at = from
        hasEnded = false
        val source = if (way == Way.AsItIs) {
            source(original, DefaultExtractorsFactory(), 1)
        } else {
            val shift = TimestampAdjuster(0).also { shift = it }
            // Our own pieces of MP4, moved to where the player counts from.
            val pieces = ExtractorsFactory {
                arrayOf(FragmentedMp4Extractor(DefaultSubtitleParserFactory(), 0, shift, null, emptyList(), null))
            }
            // It would begin from the front again by itself. We know where somebody was.
            source("${converted(from / 1000.0, way == Way.Converted)}".toUri(), pieces, 0)
        }
        if (way == Way.AsItIs) player.setMediaSource(source, from) else player.setMediaSource(source)
        player.prepare()
    }

    /** It tries so many times without a word. After that, a line says that the connection is lost, and we go on trying. */
    private fun source(address: Uri, reader: ExtractorsFactory, silently: Int) =
        ProgressiveMediaSource.Factory(DefaultDataSource.Factory(context, connection), reader)
            .setLoadErrorHandlingPolicy(DefaultLoadErrorHandlingPolicy(silently))
            .createMediaSource(MediaItem.fromUri(address))

    fun toggle() {
        when {
            hasEnded -> goTo(0)
            player.playWhenReady -> return player.pause()
        }
        player.play()
    }

    fun pause() = player.pause()

    fun goTo(moment: Long) {
        val to = moment.coerceIn(0, length.coerceAtLeast(0))
        at = to
        hasEnded = false
        if (way == Way.AsItIs) player.seekTo(to) else begin(way, to)
    }

    fun nextSpeed() {
        speed = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.size]
        player.setPlaybackSpeed(speed)
    }

    /** Where it is now. Whoever shows it asks a few times in a second. */
    fun look() {
        if (hasEnded || player.playbackState == Player.STATE_IDLE) return
        at = real(player.currentPosition)
        ready = real(player.bufferedPosition)
    }

    private fun real(position: Long): Long {
        if (way == Way.AsItIs) return position
        val offset = shift.timestampOffsetUs
        return if (offset == C.TIME_UNSET) from else maxOf(0, position - offset / 1000 - LATER)
    }

    override fun onIsPlayingChanged(isPlaying: Boolean) {
        this.isPlaying = isPlaying
    }

    override fun onPlaybackStateChanged(state: Int) {
        isWaiting = state == Player.STATE_BUFFERING
        if (state == Player.STATE_READY) {
            isLost = false
            tries = 0
            if (way == Way.AsItIs && player.duration != C.TIME_UNSET) length = player.duration
        }
        if (state == Player.STATE_ENDED) end()
    }

    private fun end() {
        look()
        // The server waits a while for somebody who paused, and then it stops. That is not the end.
        val isEarly = way != Way.AsItIs && length > 0 && at < length - 2000 && at > from
        if (isEarly) return begin(way, at)
        if (length > 0) at = length
        hasEnded = true
    }

    override fun onTracksChanged(tracks: Tracks) {
        if (way != Way.AsItIs || tracks.isEmpty) return
        val isUnknown = listOf(C.TRACK_TYPE_VIDEO, C.TRACK_TYPE_AUDIO).any {
            tracks.containsType(it) && !tracks.isTypeSupported(it, true)
        }
        // What this phone does not know at all, it leaves out and says nothing.
        val isMissing = !tracks.containsType(if (isVideo) C.TRACK_TYPE_VIDEO else C.TRACK_TYPE_AUDIO)
        if (isUnknown || isMissing) scope.launch { if (way == Way.AsItIs) begin(Way.Packed, at) }
    }

    override fun onPlayerError(error: PlaybackException) {
        look()
        val refused = generateSequence(error.cause) { it.cause }
            .filterIsInstance<HttpDataSource.InvalidResponseCodeException>().firstOrNull()
        val isConnection = error.errorCode in 2000..2999 &&
            error.errorCode != PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE
        when {
            refused != null -> fail(Refused(refused.responseCode, reason(refused.responseBody)), at)

            isConnection -> tryAgain()

            way == Way.AsItIs -> begin(Way.Packed, at)

            // What came was right, and still this phone did not know it.
            way == Way.Packed -> begin(Way.Converted, at)

            else -> fail(Broken(), at)
        }
    }

    private fun tryAgain() {
        isLost = true
        isWaiting = true
        tries += 1
        scope.launch {
            delay(minOf(tries, 5) * 1000L)
            if (way == Way.AsItIs) player.prepare() else begin(way, at)
        }
    }

    private fun reason(body: ByteArray) =
        runCatching { json.decodeFromString<ApiError>(body.decodeToString()).message }.getOrDefault("")

    fun close() = player.release()

    private companion object {
        val SPEEDS = listOf(1f, 1.25f, 1.5f, 2f, 0.5f)
    }
}
