package app.raffdrive.view

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.files.pictureOf
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Mosaic
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.breathing
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import kotlinx.coroutines.delay

/** How far something is that takes longer. */
class Coming(val here: Long, val all: Long)

/**
 * Until a file is here: what the list knows of it, large. Only if it takes a moment, tiles say how
 * far it is, or `slow` says why.
 */
@Composable
fun Waiting(item: Entry?, coming: Coming? = null, slow: String? = null) {
    var isSlow by remember { mutableStateOf(false) }
    var isVerySlow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(300)
        isSlow = true
        delay(3000)
        isVerySlow = true
    }
    Box(Modifier.fillMaxSize(), Alignment.Center) {
        val picture = item?.let { known(it, Modifier.fillMaxWidth()) }
        if (!isSlow) return@Box
        val reason = slow.takeIf { isVerySlow }
        if (coming != null || reason != null) {
            val words = LocalWords.current
            val back = Look.colours.night.copy(alpha = 0.8f)
            Column(
                Modifier.padding(32.dp).widthIn(max = 320.dp).background(back, Look.control).padding(20.dp, 16.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterHorizontally
            ) {
                Mosaic(Modifier.fillMaxWidth().breathing(coming == null), isOnDark = true) {
                    coming?.run { here.toFloat() / all.coerceAtLeast(1) } ?: 1f
                }
                val text = coming?.run { stringResource(R.string.upload_size, words.size(here), words.size(all)) }
                Text(text ?: reason.orEmpty(), color = Color.White, style = Look.small, textAlign = TextAlign.Center)
            }
        } else if (picture != true) {
            Skeleton(Modifier.padding(24.dp)) {
                Box(Modifier.fillMaxWidth().height(280.dp).background(Color.White.copy(alpha = 0.14f), Look.control))
            }
        }
    }
}

/** The best picture of a file that is here already, or comes quickly. Is there one? */
@Composable
fun known(item: Entry, modifier: Modifier, isLarge: Boolean = false): Boolean {
    val context = LocalContext.current
    val login = context.raff.login
    val small = pictureOf(item, login)
    val address = (if (isLarge) pictureOf(item, login, true) else null) ?: small ?: return false
    val request = remember(address) {
        ImageRequest.Builder(context).data(address).memoryCacheKey(address).placeholderMemoryCacheKey(small).build()
    }
    AsyncImage(request, null, modifier, contentScale = ContentScale.Fit)
    return true
}
