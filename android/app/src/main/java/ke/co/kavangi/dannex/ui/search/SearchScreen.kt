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
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SkeletonHit
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.heldWhile
import ke.co.kavangi.dannex.ui.oneui.settled
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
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
    val vm: SearchViewModel = viewModel { SearchViewModel(GraphSearchLink(g), createSavedStateHandle()) }
    val ui by vm.ui.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val loaded by g.computers.loaded.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    val list = rememberLazyListState()
    var filters by remember { mutableStateOf(false) }
    val nearEnd by remember { derivedStateOf { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 >= list.layoutInfo.totalItemsCount - 4 } }
    LaunchedEffect(nearEnd) { if (nearEnd) vm.more() }

    val now = shown(ui, computers.isNotEmpty())
    // An answer quicker than a moment never flashes the rows' shapes: what was shown stays meanwhile.
    val longLoad = settled(now == Shown.Loading, afterMs = 200)
    val shownNow = heldWhile(now == Shown.Loading && !longLoad, now)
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
        // The paired computers not read yet (the app's first moments): nothing to say yet, not "pair one".
        if (!loaded) return@LargeTitleScreen
        if (shownNow == Shown.NoComputer) {
            item(key = "none") {
                EmptyState(
                    stringResource(R.string.search_needs_computer_title),
                    stringResource(R.string.search_needs_computer_text),
                    scene = Scene.COMPUTER,
                    action = { PillButton(stringResource(R.string.action_pair), onClick = openPair) },
                )
            }
            return@LargeTitleScreen
        }
        item(key = "box") {
            SearchBox(
                ui.query, vm::setQuery, onSearch = vm::search, onFilters = { filters = !filters },
                // New words over the results shown: they stay until the new ones come, the box at work.
                renewing = ui.loading && ui.hits.isNotEmpty() && ui.loadingPage == 1,
            )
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
                EmptyState(stringResource(R.string.search_old_title), stringResource(R.string.search_old_text), scene = Scene.COMPUTER)
            }
            is Shown.Away -> item(key = "away") {
                EmptyState(
                    stringResource(R.string.search_away_title, name),
                    // Asked again by itself: said once (busy's own words already say "Trying again").
                    failureText(s.failure) + if (s.retrying && s.failure != Failure.BUSY) "\n\n" + stringResource(R.string.search_asking_again) else "",
                    scene = Scene.COMPUTER,
                    waiting = s.retrying,
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            is Shown.Failed -> item(key = "fail") {
                EmptyState(
                    stringResource(R.string.search_failed_title), failureText(s.failure),
                    scene = Scene.SEARCH,
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            Shown.LookingUp -> item(key = "lookup") {
                EmptyState(stringResource(R.string.search_looking_up_title), stringResource(R.string.search_looking_up_text), scene = Scene.SEARCH, waiting = true)
            }
            Shown.LookupFailed -> item(key = "lookup-none") {
                EmptyState(
                    stringResource(R.string.search_lookup_failed_title), stringResource(R.string.search_lookup_failed_text),
                    scene = Scene.SEARCH,
                    action = { SoftButton(stringResource(R.string.action_try_again), onClick = vm::search) },
                )
            }
            Shown.Loading -> {
                item(key = "asking") { AskingLine(name, Modifier.animateItem()) }
                items(SKELETON_HITS) { i -> CardSegment(i, SKELETON_HITS, Modifier.animateItem()) { SkeletonHit(index = i) } }
            }
            is Shown.Empty -> item(key = "empty") {
                EmptyState(
                    stringResource(R.string.search_empty_title, name), stateText(s.state, name),
                    scene = Scene.SEARCH,
                    // Its look for torrents at work: the comet goes round while it collects.
                    waiting = s.state == "starting" || s.state == "crawling",
                )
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
                    scene = Scene.SEARCH,
                    waiting = s.lookingMore != null,
                    action = if (s.lookingMore == null) {
                        { SoftButton(stringResource(R.string.action_search_now), onClick = vm::lookMore) }
                    } else {
                        null
                    },
                )
            }
            Shown.Hint -> item(key = "hint") {
                EmptyState(stringResource(R.string.search_hint_title), stringResource(R.string.search_hint_text), scene = Scene.SEARCH)
            }
        }
        // The next page asked for: its first row's shape ends the card while it comes.
        val more = ui.loading && ui.hits.isNotEmpty() && ui.loadingPage > 1
        val rows = ui.hits.size + if (more) 1 else 0
        itemsIndexed(ui.hits, key = { _, h -> h.hash }) { i, h ->
            CardSegment(i, rows, Modifier.animateItem()) {
                HitRow(h, fmt) { vm.computer()?.let { openResult(it, h.hash) } }
            }
        }
        if (more) item(key = "more") { CardSegment(rows - 1, rows, Modifier.animateItem()) { SkeletonHit(index = ui.hits.size) } }
    }
}

/** How many result rows' shapes show while the first page comes (about a screen of them). */
private const val SKELETON_HITS = 6

private fun androidx.compose.foundation.lazy.LazyListScope.items(n: Int, content: @Composable androidx.compose.foundation.lazy.LazyItemScope.(Int) -> Unit) =
    repeat(n) { i -> item(key = "skeleton-$i") { content(i) } }

/** Over the rows' shapes while the first page comes: who is asked (TalkBack says it too). */
@Composable
internal fun AskingLine(name: String, modifier: Modifier = Modifier) {
    Text(
        stringResource(R.string.search_asking, name),
        style = MaterialTheme.typography.bodyMedium,
        color = Ddm.colors.textSecondary,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Readable.then(modifier).padding(horizontal = 28.dp, vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
    )
}

@Composable
internal fun SearchBox(query: String, onQuery: (String) -> Unit, onSearch: () -> Unit, onFilters: () -> Unit, renewing: Boolean = false) {
    val c = Ddm.colors
    Box(Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(CircleShape).background(c.card)) {
        Row(Modifier.padding(start = 18.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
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
        // The comet along the box's foot while the new words' results come.
        if (renewing) CometProgress(null, Flow.RUNNING, Modifier.align(Alignment.BottomCenter).padding(horizontal = 26.dp, vertical = 4.dp), height = 2.dp)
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
internal fun HitRow(h: Hit, fmt: ke.co.kavangi.dannex.core.Formats, onClick: () -> Unit) {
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
        scene = Scene.COMPUTER,
        // The computer asked, then its person: the comet goes round it until the search is on.
        waiting = asked == AskOn.ASKING || asked == AskOn.ASKED,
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
