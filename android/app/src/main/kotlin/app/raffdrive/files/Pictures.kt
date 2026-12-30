package app.raffdrive.files

import android.content.Context
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.painter.ColorPainter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import app.raffdrive.api.models.Scan
import app.raffdrive.login.Login
import app.raffdrive.login.Who
import app.raffdrive.net.contentOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Look
import coil3.ImageLoader
import coil3.compose.AsyncImage
import coil3.disk.DiskCache
import coil3.disk.directory
import coil3.gif.AnimatedImageDecoder
import coil3.gif.GifDecoder
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.ImageRequest
import coil3.request.transitionFactory
import coil3.transition.CrossfadeTransition
import java.io.File
import okhttp3.OkHttpClient

/** The key of this phone goes to our server and to nobody else. */
fun signed(http: OkHttpClient, login: Login): OkHttpClient = http.newBuilder().addInterceptor { chain ->
    val request = chain.request()
    val api = (login.who.value as? Who.Somebody)?.api
    val isOurs = api != null && request.url.toString().startsWith(api.address.toString())
    chain.proceed(if (isOurs) api.sign(request.newBuilder()).build() else request)
}.build()

/** Loads the pictures of files. A version never changes, so what this phone has once is good for ever. */
fun pictureLoader(context: Context, http: OkHttpClient): ImageLoader = ImageLoader.Builder(context)
    .components {
        add(OkHttpNetworkFetcherFactory(callFactory = { http }))
        // Pictures that move. Before Android 9, the phone itself cannot do that.
        add(if (Build.VERSION.SDK_INT >= 28) AnimatedImageDecoder.Factory() else GifDecoder.Factory())
    }
    .diskCache {
        DiskCache.Builder().directory(context.cacheDir.resolve("pictures")).maxSizeBytes(250_000_000).build()
    }
    // With its exact size, a page also shows its top while it fades in, and not its middle.
    .transitionFactory(CrossfadeTransition.Factory(120, preferExactIntrinsicSize = true))
    .build()

/** Others wait until the virus scanner is done, and nobody sees a virus. */
private fun isReady(item: Entry, who: Who): Boolean =
    if (item.scan == null) (who as? Who.Somebody)?.account?.scansFiles == false else item.scan != Scan.infected

/** The address of a picture of what is in the file, if there is one. */
fun pictureOf(item: Entry, login: Login, isLarge: Boolean = false): String? {
    val who = login.who.value as? Who.Somebody ?: return null
    if (item.isFolder || !(if (isLarge) item.hasLarge else item.hasSmall) || !isReady(item, who)) return null
    return who.api.at("files/${item.id}/picture").newBuilder().addQueryParameter("version", item.version)
        .addQueryParameter("large", "$isLarge").build().toString()
}

/** The address of a picture for the whole screen: a large one, or the file itself if this phone can draw it. */
fun wholePictureOf(item: Entry, login: Login): String? {
    val who = login.who.value as? Who.Somebody ?: return null
    if (item.scan == Scan.infected) return null
    val isDrawn = item.what == Kind.Picture && endingOf(item.name) in drawn
    if (isDrawn && !item.hasLarge) return who.api.contentOf(item.id, item.version).toString()
    return pictureOf(item, login, true) ?: pictureOf(item, login)
}

/** The picture itself, if it is on this phone and the phone can draw it. */
fun pictureHere(item: Entry, copies: Copies): File? {
    val ending = endingOf(item.name)
    val canDraw = ending in drawn || (ending in iPhone && Build.VERSION.SDK_INT >= 28)
    return if (canDraw && item.scan != Scan.infected) copies.have(item) else null
}

private val iPhone = setOf("heic", "heif")

/** What every phone since Android 8 can draw. */
private val drawn = setOf("jpg", "jpeg", "png", "gif", "webp", "bmp")

/** What is in a file, small. Whatever has no picture shows its icon. */
@Composable
fun Picture(item: Entry, modifier: Modifier = Modifier, isSmall: Boolean = true, shape: Shape = Look.icon) {
    val context = LocalContext.current
    // As small as an icon, a page is only white.
    val address = remember(item) {
        if (isSmall && item.isPage) null else pictureOf(item, context.raff.login)
    }
    if (address == null) return FileIcon(item, modifier)
    val request = remember(address) { ImageRequest.Builder(context).data(address).memoryCacheKey(address).build() }
    val waits = Look.colours.line
    AsyncImage(
        request,
        null,
        // Many drawings are black on nothing, so it is white behind them, in the dark too.
        modifier.clip(shape).background(Color.White),
        placeholder = remember(waits) { ColorPainter(waits) },
        error = tileOf(item),
        // The title of a page is at its top.
        alignment = if (item.isPage) Alignment.TopCenter else Alignment.Center,
        contentScale = ContentScale.Crop
    )
}
