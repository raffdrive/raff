@file:OptIn(UnstableApi::class, ExperimentalMaterial3Api::class)

package app.raffdrive.view

import android.content.Context
import android.content.pm.ActivityInfo
import android.os.Build
import android.text.format.DateUtils
import androidx.activity.compose.LocalActivity
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.compose.ContentFrame
import androidx.media3.ui.compose.SURFACE_TYPE_SURFACE_VIEW
import androidx.media3.ui.compose.SURFACE_TYPE_TEXTURE_VIEW
import app.raffdrive.R
import app.raffdrive.files.FileIcon
import app.raffdrive.files.Kind
import app.raffdrive.files.what
import app.raffdrive.net.contentOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.Look
import app.raffdrive.ui.breathing
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.toBitmap
import java.io.IOException
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** A film or a song. It plays at once if somebody opened exactly this one. */
@Composable
fun FilmPage(item: Entry, frame: Frame, isHere: Boolean, isFirst: Boolean, room: PaddingValues) {
    val context = LocalContext.current
    val raff = context.raff
    val scope = rememberCoroutineScope()
    val isVideo = item.what == Kind.Video
    var isWanted by remember { mutableStateOf(isFirst) }
    var start by remember(item.version) { mutableStateOf(0L) }
    var trouble by remember(item.version) { mutableStateOf<IOException?>(null) }
    var film by remember { mutableStateOf<Film?>(null) }

    // Only one plays, and only as long as somebody is here.
    DisposableEffect(item.version, isHere && isWanted && trouble == null) {
        if (isHere && isWanted && trouble == null) {
            val api = raff.login.api
            val address = { from: Double, all: Boolean ->
                api.at("files/${item.id}/film").newBuilder().addQueryParameter("version", item.version)
                    .addQueryParameter("from", "$from").addQueryParameter("convert", "$all").build()
            }
            val original = raff.copies.have(item)?.toUri() ?: "${api.contentOf(item.id, item.version)}".toUri()
            film = Film(context, raff.asMe, original, address, isVideo, scope) { error, at ->
                start = at
                trouble = error
            }.apply { begin(start) }
        }
        onDispose {
            film?.close()
            film = null
        }
    }
    if (!isHere) LaunchedEffect(Unit) { isWanted = false }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { film?.pause() }

    trouble?.let {
        return Failed(item, frame, it) {
            trouble = null
            isWanted = true
        }
    }
    val now = film
    val scenes by produceState<ImageBitmap?>(null, item.version, now != null) {
        if (now != null && isVideo && value == null) value = scenesOf(context, item)
    }
    if (now != null) {
        Follow(now, isVideo)
        // Whoever only watches does not need the buttons.
        LaunchedEffect(frame.hasBars, now.isPlaying, now.isWaiting) {
            if (!isVideo || !frame.hasBars || !now.isPlaying || now.isWaiting) return@LaunchedEffect
            delay(3500)
            frame.hasBars = false
        }
        if (now.hasEnded) LaunchedEffect(Unit) { frame.hasBars = true }
    }
    if (isVideo) {
        Picture(item, now, frame)
    } else {
        Cover(item, now, room) { isWanted = true }
    }
    if (now == null) {
        Box(Modifier.fillMaxSize(), Alignment.Center) { if (isVideo) BigPlay { isWanted = true } }
    } else if (isVideo) {
        AnimatedVisibility(frame.hasBars, enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize().padding(room), Alignment.BottomCenter) {
                Buttons(
                    now,
                    true,
                    frame.turn == null,
                    scenes,
                    Modifier.background(Look.colours.night.copy(alpha = 0.86f))
                )
            }
        }
    }
}

/** The time goes on, and the screen stays on. */
@Composable
private fun Follow(film: Film, isVideo: Boolean) {
    LaunchedEffect(film) {
        while (true) {
            film.look()
            delay(200)
        }
    }
    val view = LocalView.current
    DisposableEffect(film.isPlaying) {
        view.keepScreenOn = film.isPlaying && isVideo
        onDispose { view.keepScreenOn = false }
    }
}

/** The first one needs less battery. Before Android 14 it does not move and fade together with the rest. */
private val AREA = if (Build.VERSION.SDK_INT >= 34) SURFACE_TYPE_SURFACE_VIEW else SURFACE_TYPE_TEXTURE_VIEW

@Composable
private fun Picture(item: Entry, film: Film?, frame: Frame) {
    val isBackward = LocalLayoutDirection.current == LayoutDirection.Rtl
    Box(
        Modifier.fillMaxSize().pointerInput(film, isBackward) {
            detectTapGestures(
                onTap = { frame.hasBars = !frame.hasBars },
                // Twice at the side: ten seconds back or forward. Films run from left to right everywhere.
                onDoubleTap = {
                    val part = it.x / size.width
                    if (film != null && part < 0.35f) film.goTo(film.at - 10_000)
                    if (film != null && part > 0.65f) film.goTo(film.at + 10_000)
                    if (film != null && part in 0.35f..0.65f) film.toggle()
                }
            )
        }
    ) {
        if (film == null) {
            known(item, Modifier.fillMaxSize(), isLarge = true)
        } else {
            ContentFrame(film.player, Modifier.fillMaxSize(), AREA, keepContentOnReset = true, shutter = {
                known(item, Modifier.fillMaxSize(), isLarge = true)
            })
        }
    }
}

@Composable
private fun BigPlay(onClick: () -> Unit) = Box(
    Modifier.size(76.dp).background(Look.colours.night.copy(alpha = 0.7f), CircleShape).clip(CircleShape)
        .clickable(role = Role.Button, onClick = onClick),
    Alignment.Center
) { Icon(painterResource(Icons.play), stringResource(R.string.film_play), Modifier.size(34.dp), Color.White) }

/** A song shows its cover, and always its buttons. */
@Composable
private fun Cover(item: Entry, film: Film?, room: PaddingValues, play: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(room).padding(24.dp),
        Arrangement.spacedBy(28.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally
    ) {
        Box(Modifier.weight(1f, fill = false).widthIn(max = 280.dp).clip(Look.panel), Alignment.Center) {
            if (!known(item, Modifier.fillMaxWidth(), isLarge = true)) FileIcon(item, Modifier.size(120.dp))
        }
        Box(Modifier.widthIn(max = 480.dp).heightIn(min = 96.dp), Alignment.Center) {
            if (film == null) BigPlay(play) else Buttons(film, false, false, null, Modifier)
        }
    }
}

@Composable
private fun Buttons(
    film: Film,
    isVideo: Boolean,
    canTurn: Boolean,
    scenes: ImageBitmap?,
    modifier: Modifier
) {
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    var isSlow by remember { mutableStateOf(false) }
    LaunchedEffect(film.isWaiting) {
        isSlow = false
        if (film.isWaiting) delay(4000)
        isSlow = film.isWaiting
    }
    Column(modifier.fillMaxWidth().windowInsetsPadding(sides).padding(horizontal = 8.dp)) {
        val why = if (film.isLost) {
            R.string.film_lost
        } else {
            R.string.film_converting.takeIf {
                isSlow && film.isConverted
            }
        }
        if (why != null) {
            Text(
                stringResource(why),
                Modifier.fillMaxWidth().padding(12.dp, 10.dp, 12.dp, 0.dp),
                Color.White,
                style = Look.small
            )
        }
        TimeLine(film, scenes)
        Row(verticalAlignment = Alignment.CenterVertically) {
            val (icon, name) = when {
                film.hasEnded -> Icons.again to R.string.film_again
                film.isPlaying || film.player.playWhenReady -> Icons.pause to R.string.film_pause
                else -> Icons.play to R.string.film_play
            }
            IconButton(icon, stringResource(name), tint = Color.White, onClick = film::toggle)
            Text("${clock(film.at)} / ${clock(film.length)}", color = Color.White, style = Look.small)
            Spacer(Modifier.weight(1f))
            val speed = film.speed.toString().removeSuffix(".0")
            val says = stringResource(R.string.film_speed, speed)
            Box(
                Modifier.size(48.dp).clip(Look.control).clickable(role = Role.Button, onClick = film::nextSpeed)
                    .semantics { contentDescription = says },
                Alignment.Center
            ) { Text("$speed×", color = Color.White, style = Look.strong, textAlign = TextAlign.Center) }
            if (canTurn) WholeButton()
        }
    }
}

private fun clock(millis: Long) = DateUtils.formatElapsedTime(millis / 1000)

/** Turns the phone, so a film is as large as it can be. */
@Composable
private fun WholeButton() {
    val activity = LocalActivity.current ?: return
    var isWhole by remember { mutableIntStateOf(activity.requestedOrientation) }
    val isOn = isWhole == ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    val name = stringResource(if (isOn) R.string.film_small else R.string.film_whole)
    IconButton(if (isOn) Icons.small else Icons.whole, name, tint = Color.White) {
        isWhole = if (isOn) {
            ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        } else {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        }
        activity.requestedOrientation = isWhole
    }
}

/** Where it is, how much is here already, and a finger that takes it somewhere else. */
@Composable
private fun TimeLine(film: Film, scenes: ImageBitmap?) {
    var held by remember { mutableStateOf<Float?>(null) }
    val length = film.length.coerceAtLeast(1).toFloat()
    val now = held ?: film.at.toFloat().coerceIn(0f, length)
    val name = stringResource(R.string.film_place)
    val white = Color.White
    val state = remember(film) { SliderState() }
    SideEffect { state.value = now / length }
    Box {
        held?.let { Moment(it / length, clock(it.toLong()), scenes) }
        Slider(
            state,
            { held = it * length },
            Modifier.fillMaxWidth().height(40.dp).padding(horizontal = 10.dp).semantics {
                contentDescription = name
                stateDescription = clock(now.toLong())
            },
            enabled = film.length > 0,
            onValueChangeFinished = {
                held?.let { film.goTo(it.toLong()) }
                held = null
            },
            thumb = { Box(Modifier.size(16.dp).background(white, CircleShape)) },
            track = {
                Box(
                    Modifier.fillMaxWidth().height(4.dp).breathing(film.isWaiting, 1f).drawBehind {
                        val isBackward = layoutDirection == LayoutDirection.Rtl
                        val round = CornerRadius(size.height / 2)
                        fun line(part: Float, ink: Color) {
                            val wide = size.width * part.coerceIn(0f, 1f)
                            val left = if (isBackward) size.width - wide else 0f
                            drawRoundRect(
                                ink,
                                Offset(left, 0f),
                                Size(wide, size.height),
                                round
                            )
                        }
                        line(1f, white.copy(alpha = 0.25f))
                        line(film.ready / length, white.copy(alpha = 0.3f))
                        line(now / length, white)
                    }
                )
            }
        )
    }
}

/** Above the finger: what happens there, and when. */
@Composable
private fun Moment(part: Float, time: String, scenes: ImageBitmap?) {
    val isBackward = LocalLayoutDirection.current == LayoutDirection.Rtl
    Column(
        Modifier.layout { it, room ->
            val all = it.measure(room.copy(minWidth = 0, maxHeight = Constraints.Infinity))
            // It lies above the line and takes no room, so nothing moves when a finger comes.
            layout(room.maxWidth, 0) {
                val middle = room.maxWidth * (if (isBackward) 1 - part else part)
                val left = (middle - all.width / 2f).coerceIn(0f, (room.maxWidth - all.width).toFloat())
                all.place(left.roundToInt(), -all.height - 4.dp.roundToPx())
            }
        }.clip(Look.control).background(Look.colours.night).padding(4.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        if (scenes != null) {
            // Fifty moments are in one picture, ten beside each other.
            val at = (part * 50).toInt().coerceIn(0, 49)
            val size = IntSize(scenes.width / 10, scenes.height / 5)
            val place = IntOffset(at % 10 * size.width, at / 10 * size.height)
            val moment = remember(scenes, at) { BitmapPainter(scenes, place, size) }
            Image(
                moment,
                null,
                Modifier.sizeIn(maxWidth = 168.dp, maxHeight = 120.dp)
                    .aspectRatio(size.width.toFloat() / size.height.coerceAtLeast(1)).clip(Look.icon)
            )
        }
        Text(time, Modifier.padding(8.dp, 2.dp), Color.White, style = Look.small)
    }
}

/** Nothing happens if there is none: the time stands above the line either way. */
private suspend fun scenesOf(context: Context, item: Entry): ImageBitmap? {
    val address = context.raff.login.api.at("files/${item.id}/scenes").newBuilder()
        .addQueryParameter("version", item.version).build().toString()
    val request = ImageRequest.Builder(
        context
    ).data(address).memoryCacheKey(address).size(coil3.size.Size.ORIGINAL).build()
    return SingletonImageLoader.get(context).execute(request).image?.toBitmap()?.asImageBitmap()
}
