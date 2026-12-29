@file:OptIn(ExperimentalMaterial3Api::class)

package app.raffdrive.files

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DateRangePicker
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDateRangePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.raffdrive.R
import app.raffdrive.api.models.Choice
import app.raffdrive.api.models.Narrow
import app.raffdrive.api.models.Offer
import app.raffdrive.raff
import app.raffdrive.ui.Bone
import app.raffdrive.ui.Button
import app.raffdrive.ui.ButtonLook
import app.raffdrive.ui.Drawer
import app.raffdrive.ui.DrawerItem
import app.raffdrive.ui.IconButton
import app.raffdrive.ui.Icons
import app.raffdrive.ui.LocalWords
import app.raffdrive.ui.Look
import app.raffdrive.ui.Skeleton
import app.raffdrive.ui.Trouble
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset

@StringRes
private fun nameOf(filter: String) = when (filter) {
    "in" -> R.string.place
    "type" -> R.string.filter_type
    "date" -> R.string.changed
    "opened" -> R.string.link_opened
    "by" -> R.string.changed_by
    "from" -> R.string.shared_by
    "tag" -> R.string.tags
    "size" -> R.string.size
    Wanted.LIKE -> R.string.similar_files
    else -> R.string.starred
}

private const val STARRED = "starred"
private val withDays = setOf("date", "opened")

/** What is on, and what else there is to choose. One row that goes on at the side. */
@Composable
fun FilterBar(
    wanted: Wanted,
    narrow: Narrow?,
    isWaiting: Boolean,
    trouble: String?,
    again: () -> Unit,
    change: (Wanted) -> Unit
) {
    val names = LocalContext.current.raff.search.names
    var open by remember { mutableStateOf<String?>(null) }
    var days by remember { mutableStateOf<String?>(null) }

    fun press(filter: String) {
        if (filter == STARRED) change(wanted.with(filter, "true")) else open = filter
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).horizontalScroll(rememberScrollState())
            .padding(horizontal = 16.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically
    ) {
        for ((filter, value) in wanted.filters) {
            val said = narrow?.active?.find { it.filter.value == filter && it.value == value }?.label
            val starred = stringResource(R.string.starred).takeIf { filter == STARRED }
            val canChange = filter != STARRED && filter != Wanted.LIKE && narrow != null
            Chip(said ?: names[filter to value] ?: starred ?: stringResource(nameOf(filter)), isOn = true, {
                change(wanted.with(filter, null))
            }, onClick = if (canChange) ({ open = filter }) else null)
        }
        for (menu in narrow?.menus.orEmpty()) {
            val filter = menu.filter.value
            if (filter in wanted.filters) continue
            Chip(stringResource(nameOf(filter)), isOn = false, hasMore = filter != STARRED) { press(filter) }
        }
        if (trouble != null) {
            Trouble(trouble)
            Button(stringResource(R.string.try_again), onClick = again)
        } else if (isWaiting) {
            Skeleton {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (width in listOf(76, 104, 112, 90)) Bone(Modifier.size(width.dp, 48.dp), Look.control)
                }
            }
        }
    }
    open?.let { filter ->
        val all = narrow?.menus?.find { it.filter.value == filter }?.choices.orEmpty()
        val chosen = wanted.filters[filter]
        // It is still there if nothing fits, or if somebody chose their own days.
        val label = chosen?.let { names[filter to it] }?.takeIf { all.none { it.value == chosen } }
        val choices = if (label == null) all else listOf(Choice(narrow?.count ?: 0, label, chosen)) + all
        Choose(filter, choices, chosen, narrow?.isMore == true, { open = null }, { days = filter }) {
            names[filter to it.value] = it.label
            change(wanted.with(filter, it.value))
        }
    }
    days?.let { filter ->
        DaysDialog(wanted.filters[filter], { days = null }) { change(wanted.with(filter, it)) }
    }
}

@Composable
private fun Choose(
    filter: String,
    choices: List<Choice>,
    chosen: String?,
    isMore: Boolean,
    onClose: () -> Unit,
    askDays: () -> Unit,
    choose: (Choice) -> Unit
) {
    val words = LocalWords.current
    Drawer(stringResource(nameOf(filter)), onClose) { close ->
        for (one in choices) {
            DrawerItem({}, one.label, isChosen = one.value == chosen, end = words.count(one.count, isMore)) {
                close { choose(one) }
            }
        }
        if (filter in withDays) {
            DrawerItem({}, stringResource(R.string.days_own)) { close(askDays) }
        }
    }
}

/** A filter. If it is on, it also has a way to take it away. */
@Composable
private fun Chip(
    text: String,
    isOn: Boolean,
    remove: (() -> Unit)? = null,
    hasMore: Boolean = false,
    onClick: (() -> Unit)?
) {
    val look = if (isOn) {
        Modifier.background(Look.colours.selected, Look.control)
    } else {
        Modifier.border(1.dp, Look.colours.field, Look.control)
    }
    Row(
        Modifier.heightIn(min = 48.dp).widthIn(max = 300.dp).then(look).clip(Look.control)
            .then(if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick))
            .padding(start = 14.dp, end = if (isOn) 0.dp else 12.dp),
        Arrangement.spacedBy(6.dp),
        Alignment.CenterVertically
    ) {
        val ink = if (isOn) Look.colours.ink else Look.colours.mute
        Text(
            text,
            Modifier.weight(1f, fill = false),
            ink,
            style = if (isOn) Look.strong else Look.body,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        if (hasMore) Icon(painterResource(Icons.open), null, Modifier.size(17.dp), ink)
        if (remove != null) {
            IconButton(
                Icons.close,
                stringResource(R.string.filter_remove, text),
                Modifier.size(48.dp),
                onClick = remove
            )
        }
        if (!isOn && !hasMore) Icon(painterResource(Icons.star), null, Modifier.size(17.dp), ink)
    }
}

/** What the typed words could also mean. They stay words until somebody takes one of these. */
@Composable
fun Offers(offers: List<Offer>, take: (Offer) -> Unit) {
    val words = LocalWords.current
    val does = stringResource(R.string.offers)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        for (offer in offers) {
            Row(
                Modifier.heightIn(min = 48.dp).background(Look.colours.soft, Look.control).clip(Look.control)
                    .clickable(onClickLabel = does, role = Role.Button) { take(offer) }.padding(horizontal = 14.dp),
                Arrangement.spacedBy(8.dp),
                Alignment.CenterVertically
            ) {
                val name = offer.filters.joinToString(" + ") { it.label }
                Text(name, color = Look.colours.softInk, style = Look.strong, maxLines = 1)
                Text(words.count(offer.count, offer.isMore), color = Look.colours.mute, style = Look.body, maxLines = 1)
            }
        }
    }
}

/** Two days and everything between them. Whoever only presses one means that one. */
@Composable
private fun DaysDialog(value: String?, onClose: () -> Unit, choose: (String) -> Unit) {
    val today = LocalDate.now()
    fun millis(day: LocalDate) = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    fun dayOf(millis: Long) = Instant.ofEpochMilli(millis).atZone(ZoneOffset.UTC).toLocalDate()
    val (from, until) = remember(value) {
        val known = value?.split("..").orEmpty().map { runCatching { LocalDate.parse(it) }.getOrNull() }
        known.firstOrNull() to known.lastOrNull()
    }
    val state = rememberDateRangePickerState(
        from?.let(::millis),
        until?.takeIf { from != null }?.let(::millis),
        yearRange = 2000..today.year,
        selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis <= millis(today)
        }
    )
    val colours = DatePickerDefaults.colors(
        containerColor = Look.colours.paper,
        dayInSelectionRangeContainerColor = Look.colours.selected,
        dayInSelectionRangeContentColor = Look.colours.ink
    )
    DatePickerDialog(
        onClose,
        {
            val first = state.selectedStartDateMillis
            Button(stringResource(R.string.days_choose), look = ButtonLook.Main, isEnabled = first != null) {
                val start = dayOf(first ?: return@Button)
                onClose()
                choose(Wanted.days(start, state.selectedEndDateMillis?.let(::dayOf) ?: start))
            }
        },
        dismissButton = { Button(stringResource(R.string.cancel), look = ButtonLook.Plain, onClick = onClose) },
        shape = Look.panel,
        tonalElevation = 0.dp,
        colors = colours
    ) {
        Column(Modifier.weight(1f, fill = false)) {
            Text(
                stringResource(R.string.days_title),
                Modifier.padding(24.dp, 20.dp, 24.dp, 8.dp).semantics { heading() },
                Look.colours.ink,
                style = Look.subtitle
            )
            DateRangePicker(state, colors = colours, title = null, headline = null, showModeToggle = false)
        }
    }
}
