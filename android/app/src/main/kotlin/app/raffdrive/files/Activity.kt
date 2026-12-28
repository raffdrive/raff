package app.raffdrive.files

import android.icu.text.ListFormatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.R
import app.raffdrive.api.models.Above
import app.raffdrive.api.models.Activity as Part
import app.raffdrive.api.models.Did
import app.raffdrive.api.models.Done
import app.raffdrive.api.models.Drive
import app.raffdrive.raff
import app.raffdrive.store.Entry
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.ROW
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.rememberDoing
import java.time.Instant

/** What happened to a file, or to a folder and everything in it. The newest first. */
@Composable
fun Activity(item: Entry) {
    val raff = LocalContext.current.raff
    val drives by raff.files.drives.collectAsStateWithLifecycle()
    val answer = remember(item.id) { raff.answers.activity(item.id) }
    LaunchedEffect(answer, item) { answer.load() }
    val doing = rememberDoing()
    val first = answer.now
    // As high as a few lines from the beginning, so the drawer does not jump when they come.
    Column(Modifier.fillMaxWidth().heightIn(min = ROW * 3)) {
        if (first == null) {
            return@Column if (answer.trouble !=
                null
            ) {
                Again(answer)
            } else {
                Skeleton { Column { repeat(3) { RowBones(it) } } }
            }
        }
        // What is older belongs to this beginning. A new one starts over.
        var older by remember(first) { mutableStateOf(listOf<Part>()) }
        for (one in (listOf(first) + older).flatMap { it.done }) Happened(one, item.id, drives)
        if (first.done.isEmpty()) {
            Text(
                stringResource(R.string.did_nothing),
                Modifier.padding(20.dp, 12.dp),
                Look.colours.mute,
                style = Look.body
            )
        }
        Trouble(doing.trouble, Modifier.padding(20.dp, 8.dp))
        (older.lastOrNull() ?: first).next?.let { next ->
            Button(
                stringResource(R.string.show_more),
                Modifier.padding(horizontal = 8.dp),
                ButtonLook.Plain,
                doing.isBusy
            ) { doing.start { older = older + raff.answers.activityAfter(item.id, next) } }
        }
    }
}

@Composable
private fun Happened(one: Done, about: String, drives: List<Drive>) {
    val words = LocalWords.current
    val (icon, text) = said(one, drives)
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(20.dp, 10.dp),
        Arrangement.spacedBy(14.dp)
    ) {
        Icon(painterResource(icon), null, Modifier.padding(top = 1.dp).size(20.dp), Look.colours.mute)
        Column(Modifier.weight(1f)) {
            val often = pluralStringResource(R.plurals.times, one.times, one.times)
            Text(
                buildAnnotatedString {
                    append(text)
                    if (one.count == 1 && one.times > 1) {
                        withStyle(SpanStyle(Look.colours.mute, fontWeight = FontWeight.Normal)) { append(" · $often") }
                    }
                },
                color = Look.colours.ink,
                style = Look.name
            )
            // With what, if that is not the thing itself or in the words already.
            val isSaid = one.did == Did.renamed || (one.count == 1 && one.items.firstOrNull()?.id == about)
            if (!isSaid) {
                val more = one.count - one.items.size
                val names = one.items.map { it.name } +
                    listOfNotNull(stringResource(R.string.count_more, more).takeIf { more > 0 })
                val list = ListFormatter.getInstance(LocalConfiguration.current.locales[0]).format(names)
                Text(list, color = Look.colours.ink, style = Look.body, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
            val who = one.person ?: stringResource(R.string.did_visitor).takeIf { one.did == Did.linkOpened }
            val date = words.short(Instant.parse(one.at).toEpochMilli())
            Text(listOfNotNull(who, date).joinToString(" · "), color = Look.colours.mute, style = Look.small)
        }
    }
}

/** The same words as on the website. */
@Composable
private fun said(one: Done, drives: List<Drive>): Pair<Int, String> {
    val myFiles = stringResource(R.string.my_files)

    fun nameOf(it: Above) = it.name.ifEmpty { drives.find { drive -> drive.folder == it.id }?.name }.orEmpty()
        .ifEmpty { myFiles }
    return when (one.did) {
        Did.folderAdded -> Icons.newFolder to stringResource(R.string.did_create)

        Did.fileAdded -> Icons.upload to stringResource(R.string.did_add)

        Did.fileSaved -> Icons.versions to stringResource(R.string.did_save)

        Did.moved -> Icons.move to when {
            one.to != null -> stringResource(R.string.did_move_to, nameOf(one.to))
            one.from != null -> stringResource(R.string.did_move_from, nameOf(one.from))
            else -> stringResource(R.string.did_move)
        }

        Did.copied -> Icons.copy to stringResource(R.string.did_copy)

        Did.renamed -> Icons.rename to if (one.oldName == null) {
            stringResource(R.string.did_rename_to, one.newName.orEmpty())
        } else {
            stringResource(R.string.did_rename, one.oldName, one.newName.orEmpty())
        }

        Did.trashed -> Icons.bin to stringResource(R.string.did_trash)

        Did.restored -> Icons.again to stringResource(R.string.did_restore)

        Did.versionRestored -> Icons.again to stringResource(R.string.did_restore_version)

        Did.deleted -> Icons.bin to stringResource(R.string.did_delete)

        Did.trashEmptied -> Icons.bin to stringResource(R.string.did_empty)

        Did.virusFound -> Icons.virus to stringResource(R.string.state_virus)

        Did.accessGiven -> Icons.shared to listOfNotNull(
            one.whom?.let { stringResource(R.string.did_share, it) } ?: stringResource(R.string.did_share_somebody),
            one.level?.let { stringResource(levels[it] ?: R.string.level_owner) }
        ).joinToString(" · ")

        Did.accessTaken ->
            Icons.unshare to
                (
                    one.whom?.let {
                        stringResource(R.string.did_unshare, it)
                    } ?: stringResource(R.string.did_unshare_somebody)
                    )

        Did.linkMade -> Icons.link to stringResource(R.string.did_link)

        Did.linkChanged -> Icons.link to stringResource(R.string.did_link_change)

        Did.linkRemoved -> Icons.unlink to stringResource(R.string.did_link_remove)

        Did.linkOpened -> Icons.look to stringResource(R.string.did_link_open)
    }
}
