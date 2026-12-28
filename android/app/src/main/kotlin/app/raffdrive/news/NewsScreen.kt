package app.raffdrive.news

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.raffdrive.Place
import app.raffdrive.R
import app.raffdrive.Raff
import app.raffdrive.api.models.News
import app.raffdrive.api.models.NewsList
import app.raffdrive.api.models.Seen
import app.raffdrive.files.Nothing
import app.raffdrive.files.RowBones
import app.raffdrive.files.quietly
import app.raffdrive.net.Answer
import app.raffdrive.raff
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.IconRow
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LineIcon
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.TopBar
import app.raffdrive.ui.Trouble
import app.raffdrive.ui.explain
import app.raffdrive.ui.readable
import app.raffdrive.ui.rememberDoing
import java.time.Instant
import kotlinx.coroutines.launch

/** The bell at the top of every main place, with how many news somebody has not seen yet. */
@Composable
fun Bell(open: (Place) -> Unit) {
    val unseen by LocalContext.current.raff.files.unseen.collectAsStateWithLifecycle()
    val name = if (unseen == 0) {
        stringResource(R.string.news)
    } else {
        pluralStringResource(R.plurals.news_unseen, unseen, unseen)
    }
    Box {
        IconButton(Icons.bell, name, tint = Look.colours.barInk) { open(Place.News) }
        if (unseen > 0) {
            Text(
                if (unseen > 99) "99+" else "$unseen",
                Modifier.align(Alignment.TopEnd).padding(top = 5.dp, end = 6.dp)
                    .background(Look.colours.gold, CircleShape).padding(horizontal = 5.dp).clearAndSetSemantics {},
                Look.colours.goldInk,
                style = Look.count,
                maxLines = 1
            )
        }
    }
}

/** What somebody should hear about, the newest first. */
@Composable
fun NewsScreen(back: () -> Unit) = Column(Modifier.fillMaxSize()) {
    val raff = LocalContext.current.raff
    TopBar(stringResource(R.string.news), back)
    val answer = remember { raff.answers.news() }
    LaunchedEffect(answer) { answer.load() }
    val first = answer.now
    if (first != null) return@Column All(first, answer)
    val trouble = answer.trouble ?: return@Column Skeleton { Column { repeat(6) { RowBones(it) } } }
    val scope = rememberCoroutineScope()
    Nothing(LocalResources.current.explain(trouble), null, isTrouble = true) {
        Button(stringResource(R.string.try_again)) { scope.launch { answer.load() } }
    }
}

@Composable
private fun All(first: NewsList, answer: Answer<NewsList>) {
    val context = LocalContext.current
    val raff = context.raff
    val doing = rememberDoing()
    // Whatever is on the screen counts as seen. It still looks new until they leave.
    val fresh = remember { mutableStateSetOf<String>() }
    LaunchedEffect(first) {
        val unseen = first.news.filterNot { it.isSeen }
        fresh += unseen.map { it.id }
        if (unseen.isNotEmpty()) quietly { raff.saw(first, answer) }
    }
    // What is older belongs to this end. As long as that stays the same, it stays too.
    var older by remember(first.next) { mutableStateOf(listOf<NewsList>()) }
    if (first.news.isEmpty()) {
        PushOffer()
        return Nothing(
            stringResource(R.string.news_none),
            stringResource(R.string.news_none_text)
        )
    }
    LazyColumn(Modifier.fillMaxSize().readable().navigationBarsPadding()) {
        item("offer") { PushOffer() }
        items((listOf(first) + older).flatMap { it.news }.distinctBy { it.id }, { it.id }) {
            One(it, !it.isSeen || it.id in fresh) { raff.lead(it, context) }
        }
        (older.lastOrNull() ?: first).next?.let { next ->
            item("more") {
                Trouble(doing.trouble, Modifier.padding(20.dp, 8.dp))
                Button(stringResource(R.string.show_more), Modifier.padding(8.dp), ButtonLook.Plain, doing.isBusy) {
                    doing.start { older = older + raff.answers.newsAfter(next) }
                }
            }
        }
    }
}

@Composable
private fun One(news: News, isNew: Boolean, open: () -> Unit) {
    val resources = LocalResources.current
    val date = LocalWords.current.short(Instant.parse(news.at).toEpochMilli())
    val from = news.ip?.let { stringResource(R.string.news_from, it) }
    val hint = listOfNotNull(resources.text(news), listOfNotNull(date, from).joinToString(" · ")).joinToString("\n")
    val press = if (news.leads) Modifier.clickable(onClick = open) else Modifier.semantics(mergeDescendants = true) {}
    val ink = if (news.isTrouble) Look.colours.danger else Look.colours.accent
    IconRow({ LineIcon(news.icon, ink) }, resources.title(news), press, hint, isStrong = isNew) {
        if (isNew) {
            val says = stringResource(R.string.news_new)
            Box(
                Modifier.padding(end = 12.dp).size(10.dp).background(Look.colours.accent, CircleShape)
                    .semantics { contentDescription = says }
            )
        }
    }
}

/** They saw these, and everything before them. */
private suspend fun Raff.saw(list: NewsList, answer: Answer<NewsList>) {
    login.api.post<Unit, _>("news/seen", Seen(list.news.first().id))
    files.sawNews()
    push.clear()
    if (answer.now === list) answer.now = list.copy(news = list.news.map { it.copy(isSeen = true) })
}
