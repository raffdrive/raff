package app.raffdrive.files

import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.core.content.FileProvider
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.MainActivity
import app.raffdrive.R
import app.raffdrive.going.GoingLine
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Notices
import app.raffdrive.ui.explain
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** Gives copies of files to other apps, which may only read them. Those that are not here yet come first. */
class Handing(
    private val context: Context,
    private val copies: Copies,
    private val life: CoroutineScope,
    private val notices: Notices
) {
    /** How far they are on their way to this phone. */
    class Hand(val name: String, val here: Long, val bytes: Long) {
        val part get() = here.toFloat() / bytes.coerceAtLeast(1)
    }

    val now = MutableStateFlow<Hand?>(null)
    private var job: Job? = null

    fun open(item: Entry) = hand(listOf(item), R.string.no_app_for) { (file) ->
        Intent(Intent.ACTION_VIEW).setDataAndType(addressOf(file), typeOf(file.name))
    }

    fun send(items: List<Entry>) = hand(items, R.string.no_app) { files ->
        val addresses = files.map(::addressOf)
        val types = files.map { typeOf(it.name) }.distinct()
        val send = if (files.size == 1) {
            Intent(Intent.ACTION_SEND).addFlags(READ).putExtra(Intent.EXTRA_STREAM, addresses[0])
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).addFlags(READ)
                .putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(addresses))
        }
        val kinds = types.map { it.substringBefore('/') }.distinct()
        send.type = types.singleOrNull() ?: kinds.singleOrNull()?.let { "$it/*" } ?: "*/*"
        // It is in Raff already.
        val us = ComponentName(context, MainActivity::class.java)
        Intent.createChooser(send, null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(us))
    }

    private fun hand(items: List<Entry>, noApp: Int, intent: (List<File>) -> Intent) {
        if (job?.isActive == true) return
        job = life.launch {
            try {
                val bytes = items.sumOf { it.bytes }
                var before = 0L
                val files = items.map { item ->
                    copies.get(item) { now.value = Hand(item.name, before + it, bytes) }.also { before += item.bytes }
                }
                context.startActivity(intent(files).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or READ))
            } catch (error: IOException) {
                notices.tell(context.resources.explain(error))
            } catch (_: ActivityNotFoundException) {
                notices.tell(context.resources.getString(noApp))
            } finally {
                now.value = null
            }
        }
    }

    fun stop() {
        job?.cancel()
    }

    private fun addressOf(file: File): Uri = FileProvider.getUriForFile(context, "${context.packageName}.outbox", file)

    private companion object {
        const val READ = Intent.FLAG_GRANT_READ_URI_PERMISSION
    }
}

/** A copy for another app that is still on its way. */
@Composable
fun HandLine(isLast: Boolean) {
    val handing = LocalContext.current.raff.handing
    val now by handing.now.collectAsStateWithLifecycle()
    val hand = now ?: return
    val words = LocalWords.current
    GoingLine(
        stringResource(R.string.handing, hand.name),
        stringResource(R.string.upload_size, words.size(hand.here), words.size(hand.bytes)),
        hand.part,
        isOver = false,
        isLast,
        trouble = null
    ) { IconButton(Icons.close, stringResource(R.string.cancel), onClick = handing::stop) }
}
