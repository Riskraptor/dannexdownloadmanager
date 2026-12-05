package ke.co.kavangi.dannex.ui.search

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.createSavedStateHandle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Skeleton
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm

/** The kinds a search can be held to, as the desktop's index names them (`search::KINDS`). */
private val TYPES = listOf(
    "" to R.string.search_type_all, "video" to R.string.search_type_video, "audio" to R.string.search_type_audio,
    "software" to R.string.search_type_software, "document" to R.string.search_type_document, "image" to R.string.search_type_image,
    "archive" to R.string.search_type_archive, "other" to R.string.search_type_other,
)

private val SORTS = listOf(
    "relevance" to R.string.search_sort_relevance, "seeds" to R.string.search_sort_seeders, "added" to R.string.search_sort_added,
    "size" to R.string.search_sort_size, "name" to R.string.search_sort_name,
)

/** The Search tab: torrents through the paired DDM's index, from home or from anywhere. */
@Composable
fun SearchScreen(openResult: (String, String) -> Unit, openTorrent: (String, Boolean) -> Unit, openPair: () -> Unit) {
    val g = rememberGraph()
    val vm: SearchViewModel = viewModel { SearchViewModel(g, createSavedStateHandle()) }
    val ui by vm.ui.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    val list = rememberLazyListState()
    var filters by remember { mutableStateOf(false) }
    val nearEnd by remember { derivedStateOf { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 >= list.layoutInfo.totalItemsCount - 4 } }
    LaunchedEffect(nearEnd) { if (nearEnd) vm.more() }

    val shownNow = shown(ui, computers.isNotEmpty())
    val name = ui.computerName ?: stringResource(R.string.search_your_computer)
    // Which computer is searched: named in the subtitle whatever the state.
    val where = (ui.computerName ?: computers.firstOrNull { it.caSha256 == vm.computer() }?.name)
        ?.let { stringResource(R.string.search_on_which, it) }
    LargeTitleScreen(
        title = stringResource(R.string.search_title),
        subtitle = listOfNotNull(
            where,
            when {
                ui.total > 0 && shownNow == Shown.Results ->
                    pluralStringResource(R.plurals.results_count, ui.total.toInt().coerceAtMost(9999), ui.total.toInt())
                ui.indexed != null -> pluralStringResource(R.plurals.search_indexed, ui.indexed!!.toInt().coerceAtMost(9999), fmt.count(ui.indexed!!)) +
                    if (ui.crawling) " · " + stringResource(R.string.search_crawling) else ""
                where == null -> stringResource(R.string.search_subtitle)
                else -> null
            },
        ).joinToString(" · "),
        state = list,
        bottomSpace = FloatingBarSpace,
    ) {
        if (shownNow == Shown.NoComputer) {
            item(key = "none") {
                EmptyState(
                    stringResource(R.string.search_needs_computer_title),
                    stringResource(R.string.search_needs_computer_text),
                    action = { PillButton(stringResource(R.string.action_pair), onClick = openPair) },
                )
            }
            return@LargeTitleScreen
        }
        item(key = "box") {
            SearchBox(ui.query, vm::setQuery, onSearch = vm::search, onFilters = { filters = !filters })
        }
        if (computers.size > 1) {
            item(key = "computers") {
                Row(Readable.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    computers.forEach { c -> FilterChip(c.name, c.caSha256 == vm.computer()) { vm.setComputer(c.caSha256) } }
                }
            }
        }
        item(key = "types") {
            Row(Readable.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TYPES.forEach { (k, label) -> FilterChip(stringResource(label), ui.type == k) { vm.setFilters(type = k) } }
            }
        }
        if (filters) {
            item(key = "filters") { Filters(ui, vm) }
        }
        when (val s = shownNow) {
            Shown.NoComputer, Shown.Results -> {}
            is Shown.Off -> item(key = "off") { OffState(s.asked, name, vm::askOn) }
            Shown.Old -> item(key = "old") {
                EmptyState(stringResource(R.string.search_old_title), stringResource(R.string.search_old_text))
            }
            is Shown.Away -> item(key = "away") {
                EmptyState(
                    stringResource(R.string.search_away_title, name), failureText(s.failure),
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            is Shown.Failed -> item(key = "fail") {
                EmptyState(
                    stringResource(R.string.search_failed_title), failureText(s.failure),
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            Shown.LookingUp -> item(key = "lookup") {
                EmptyState(stringResource(R.string.search_looking_up_title), stringResource(R.string.search_looking_up_text))
            }
            Shown.LookupFailed -> item(key = "lookup-none") {
                EmptyState(
                    stringResource(R.string.search_lookup_failed_title), stringResource(R.string.search_lookup_failed_text),
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            Shown.Loading -> items(6) { i -> CardSegment(i, 6) { Skeleton() } }
            is Shown.Empty -> item(key = "empty") {
                EmptyState(stringResource(R.string.search_empty_title, name), stateText(s.state, name))
            }
            is Shown.Nothing -> item(key = "nothing") {
                val growth = if (s.perHour > 0) {
                    pluralStringResource(R.plurals.search_growing, s.indexed.toInt().coerceAtMost(9999), fmt.count(s.indexed), fmt.count(s.perHour.toLong()))
                } else {
                    pluralStringResource(R.plurals.search_indexed, s.indexed.toInt().coerceAtMost(9999), fmt.count(s.indexed))
                }
                EmptyState(
                    stringResource(R.string.search_nothing_title),
                    listOf(
                        growth,
                        s.lookingMore?.let { pluralStringResource(R.plurals.search_looking_more, it, it) } ?: stringResource(R.string.search_nothing_text),
                        if (s.state == "off") stringResource(R.string.search_nothing_off) else "",
                    ).filter { it.isNotEmpty() }.joinToString("\n\n"),
                    action = if (s.lookingMore == null) {
                        { SoftButton(stringResource(R.string.action_search_now), onClick = vm::lookMore) }
                    } else {
                        null
                    },
                )
            }
            Shown.Hint -> item(key = "hint") {
                EmptyState(stringResource(R.string.search_hint_title), stringResource(R.string.search_hint_text))
            }
        }
        itemsIndexed(ui.hits, key = { _, h -> h.hash }) { i, h ->
            CardSegment(i, ui.hits.size) {
                HitRow(h, fmt) { vm.computer()?.let { openResult(it, h.hash) } }
            }
        }
        if (ui.loading && ui.hits.isNotEmpty()) item(key = "more") { Skeleton(Modifier.padding(horizontal = 12.dp)) }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.items(n: Int, content: @Composable (Int) -> Unit) =
    repeat(n) { i -> item(key = "skeleton-$i") { content(i) } }

@Composable
private fun SearchBox(query: String, onQuery: (String) -> Unit, onSearch: () -> Unit, onFilters: () -> Unit) {
    val c = Ddm.colors
    Row(
        Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(CircleShape).background(c.card).padding(start = 18.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = c.textSecondary)
        Spacer(Modifier.width(10.dp))
        Box(Modifier.weight(1f).padding(vertical = 16.dp)) {
            if (query.isEmpty()) Text(stringResource(R.string.search_box_hint), color = c.textSecondary, style = MaterialTheme.typography.bodyLarge)
            BasicTextField(
                value = query,
                onValueChange = onQuery,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                cursorBrush = SolidColor(c.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                modifier = Modifier.fillMaxWidth().testTag("search-box"),
            )
        }
        if (query.isNotEmpty()) {
            Icon(Icons.Rounded.Close, stringResource(R.string.action_clear), tint = c.textSecondary,
                modifier = Modifier.clip(CircleShape).clickable { onQuery("") }.padding(10.dp))
        }
        Icon(Icons.Rounded.Tune, stringResource(R.string.search_filters), tint = c.accent,
            modifier = Modifier.clip(CircleShape).clickable(onClick = onFilters).padding(10.dp))
    }
}

@Composable
private fun Filters(ui: SearchUi, vm: SearchViewModel) {
    Column(Readable.padding(horizontal = 12.dp, vertical = 4.dp).clip(RoundedCornerShape(22.dp)).background(Ddm.colors.card).padding(14.dp)) {
        Text(stringResource(R.string.search_sort), style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SORTS.forEach { (k, label) -> FilterChip(stringResource(label), ui.sort == k) { vm.setFilters(sort = k) } }
            FilterChip(stringResource(R.string.search_sort_reversed), ui.reversed) { vm.setFilters(reversed = !ui.reversed) }
        }
        Text(stringResource(R.string.search_size), style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(null to null, null to 700L, 700L to 4096L, 4096L to null).forEach { (min, max) ->
                val label = when {
                    min == null && max == null -> stringResource(R.string.search_size_any)
                    min == null -> stringResource(R.string.search_size_under, "700 MB")
                    max == null -> stringResource(R.string.search_size_over, "4 GB")
                    else -> stringResource(R.string.search_size_between, "700 MB", "4 GB")
                }
                FilterChip(label, ui.minMb == min && ui.maxMb == max) { vm.setFilters(minMb = min, maxMb = max) }
            }
        }
    }
}

@Composable
private fun HitRow(h: Hit, fmt: ke.co.kavangi.dannex.core.Formats, onClick: () -> Unit) {
    val c = Ddm.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 18.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        KindIcon(h.name, torrent = h.files > 1)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(h.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                val seeds = h.seeds ?: -1
                Box(Modifier.size(8.dp).clip(CircleShape).background(if (seeds > 10) c.good else if (seeds > 0) c.warn else c.textSecondary))
                Spacer(Modifier.width(6.dp))
                Text(
                    listOfNotNull(
                        swarmText(h),
                        if (h.size > 0) fmt.size(h.size) else null,
                        h.added?.let { dateOf(it) },
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                )
            }
        }
    }
}


/** A result's swarm as the DHT last estimated it, or that it was never checked. */
@Composable
fun swarmText(h: Hit): String =
    if (h.seeds == null) stringResource(R.string.search_swarm_unknown) else stringResource(R.string.search_seeders, h.seeds, h.peers ?: 0)

/** A date from Unix seconds, as the phone writes short dates. */
fun dateOf(seconds: Long): String = java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM).format(java.util.Date(seconds * 1000))

/**
 * Torrent search off on the computer: ask it to turn it on (the computer asks the person on its
 * screen; this phone never turns it on itself), and the steps to do it there.
 */
@Composable
private fun OffState(asked: AskOn, name: String, askOn: () -> Unit) {
    val steps = stringResource(R.string.search_off_steps, name)
    val text = when (asked) {
        AskOn.NOT_ASKED, AskOn.ASKING -> stringResource(R.string.search_off_ask_text, name) + "\n\n" + steps
        AskOn.ASKED -> stringResource(R.string.search_off_asked, name)
        AskOn.ALREADY_ON -> stringResource(R.string.search_off_already_on, name)
        AskOn.FAILED -> stringResource(R.string.search_off_ask_failed, name) + "\n\n" + steps
    }
    EmptyState(
        stringResource(R.string.search_off_on, name),
        text,
        action = when (asked) {
            AskOn.NOT_ASKED, AskOn.FAILED -> {
                { PillButton(stringResource(R.string.search_ask_on, name), onClick = askOn) }
            }
            AskOn.ASKED -> {
                { SoftButton(stringResource(R.string.search_ask_again), onClick = askOn) }
            }
            AskOn.ASKING, AskOn.ALREADY_ON -> null
        },
    )
}

/** What the computer's look for torrents does now, for an index that holds nothing yet. */
@Composable
private fun stateText(state: String, name: String): String = when (state) {
    "starting" -> stringResource(R.string.search_state_starting, name)
    "crawling" -> stringResource(R.string.search_state_crawling, name)
    "waiting-metered" -> stringResource(R.string.search_state_metered, name)
    "waiting-plan" -> stringResource(R.string.search_state_plan, name)
    "waiting-downloads" -> stringResource(R.string.search_state_downloads, name)
    "no-network" -> stringResource(R.string.search_state_no_network, name)
    else -> stringResource(R.string.search_state_other, name)
}
