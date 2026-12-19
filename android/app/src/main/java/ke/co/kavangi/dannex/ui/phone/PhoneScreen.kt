package ke.co.kavangi.dannex.ui.phone

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.BatterySaver
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SelectAll
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.downloads.Receiving
import ke.co.kavangi.dannex.queues.NextUp
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.remote.Via
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.ui.LocalTabBarHidden
import ke.co.kavangi.dannex.ui.Width
import ke.co.kavangi.dannex.ui.oneui.ActionCapsule
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BarAction
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.CometScene
import ke.co.kavangi.dannex.ui.oneui.DetailsPane
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.SwipeAction
import ke.co.kavangi.dannex.ui.oneui.SwipeRow
import ke.co.kavangi.dannex.ui.oneui.heldWhile
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.oneui.settled
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.windowWidth
import kotlinx.coroutines.launch

/** How many download rows' shapes show while the lists are read. */
private const val LOADING_ROWS = 4

/** Where the Downloads page leads. */
class PhoneNav(
    val torrent: (String) -> Unit,
    val add: () -> Unit,
    val addSeveral: () -> Unit,
    val settings: () -> Unit,
    val pair: () -> Unit,
    val queues: () -> Unit,
    /** A download's own page. */
    val download: (Long) -> Unit,
    /** A web page, in the Browser tab. */
    val page: (String) -> Unit,
)

/** The Downloads page: downloads and torrents on this phone, what moves now first in mind. */
@Composable
fun PhoneScreen(focus: Long?, onFocused: () -> Unit, nav: PhoneNav) {
    val g = rememberGraph()
    val vm: PhoneViewModel = viewModel { PhoneViewModel(g) }
    val ui by vm.ui.collectAsStateWithLifecycle()
    val selected by vm.selected.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val computerStates by g.computers.states.collectAsStateWithLifecycle()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val queues by g.queues.list.collectAsStateWithLifecycle()
    val vias = mapOf(
        Via.HOME to stringResource(R.string.via_home), Via.ANYWHERE_DIRECT to stringResource(R.string.via_direct), Via.ANYWHERE_RELAYED to stringResource(R.string.via_relay),
    )
    val scope = rememberCoroutineScope()
    // Pairing skipped at the first start: a card to come back to it (not for a moment while the
    // computers are read: settled).
    val setup = settled(computers.isEmpty() && settings.welcomeDone && !settings.setupHidden, 900) && selected.isEmpty()
    val fmt = rememberFormats()
    val context = LocalContext.current
    val list = rememberLazyListState()
    // A finished download's sheet; on wide screens the download beside the list.
    var sheet by rememberSaveable { mutableStateOf<Long?>(null) }
    var pane by rememberSaveable { mutableStateOf<Long?>(null) }
    var menu by remember { mutableStateOf(false) }
    var sorting by rememberSaveable { mutableStateOf(false) }
    var searching by rememberSaveable { mutableStateOf(false) }
    var keepRunning by rememberSaveable { mutableStateOf(false) }
    val snacks = rememberSnackState()
    val haptics = LocalHapticFeedback.current
    val asks = rememberDownloadAsks(vm, snacks, queues, onRemoved = { pane = null })
    val acts = remember(vm, asks, context) { actsOf(context, vm, asks) }
    val selecting = selected.isNotEmpty()
    // While rows are ticked, nothing new comes in above them: the notices wait for the
    // selection to close (the rows themselves are held by the view model).
    val banners = heldWhile(selecting, rememberBanners(hasItems = ui.all > 0, showHow = { keepRunning = true }))
    val waitingForWifi = heldWhile(selecting, ui.waitingForWifi)
    val batterySaver = heldWhile(selecting, ui.batterySaver)
    // A selection's actions take the bottom: the tab bar steps aside meanwhile.
    val barHidden = LocalTabBarHidden.current
    LaunchedEffect(selecting) { barHidden?.value = selecting }
    DisposableEffect(Unit) { onDispose { barHidden?.value = false } }
    fun closeSearch() {
        searching = false
        vm.search("")
    }
    // Back closes the search, and before it the selection.
    BackHandler(enabled = searching && !selecting) { closeSearch() }
    BackHandler(enabled = selecting) { vm.clearSelection() }

    // Wide screens (tablets, unfolded phones, landscape): a download beside the list.
    val wide = windowWidth() == Width.EXPANDED
    LaunchedEffect(focus) {
        if (focus != null) {
            val done = g.downloads.items.value.firstOrNull { it.id == focus }?.state.let { it == null || it == DownloadState.DONE }
            when {
                wide -> pane = focus
                done -> sheet = focus
                else -> nav.download(focus)
            }
            onFocused()
        }
    }

    // What was taken off, here or on a download's page: said, with its Undo.
    val undo = stringResource(R.string.action_undo)
    fun sayGone(count: Int, title: String, back: () -> Unit) = snacks.show(
        if (count == 1) context.getString(R.string.swipe_removed, title) else context.resources.getQuantityString(R.plurals.removed_count, count, count), undo, back,
    )
    LaunchedEffect(Unit) { vm.gone.collect { sayGone(it.what.size, it.what.first().title, it.undo) } }
    LaunchedEffect(Unit) { vm.said.collect { if (it.isNotEmpty()) snacks.show(it) } }

    val subtitle = when {
        ui.totals.running > 0 -> pluralStringResource(R.plurals.running_count, ui.totals.running, ui.totals.running) + " · " + fmt.speed(ui.totals.speed)
        ui.all > 0 -> pluralStringResource(R.plurals.items_count, ui.all, ui.all)
        !ui.loaded -> null
        else -> stringResource(R.string.phone_subtitle_empty)
    }
    // The lists not read yet (the app's first moments): their rows' shapes if it lasts, never
    // "Nothing downloading" for a moment.
    val slowRead = settled(!ui.loaded, afterMs = 250)
    val rests = remember(queues, ui.next) { queues.mapNotNull { q -> restWords(q, g.queues.standing(q), context, fmt)?.let { q.id to it } }.toMap() }

    Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).fillMaxSize()) {
            LargeTitleScreen(
                title = if (!selecting) stringResource(R.string.phone_title) else pluralStringResource(R.plurals.selected_count, selected.size, selected.size),
                subtitle = if (!selecting) subtitle else null,
                state = list,
                // The same room at the bottom whether the tab bar or a selection's actions float
                // there (both over the list): the list doesn't resize when the first row is ticked.
                bottomSpace = FloatingBarActionSpace,
                // Still a tab while selecting: its large title stays (a sub-screen's small header
                // would move every row up).
                subScreen = false,
                navigation = if (selecting) ({ ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_cancel_selection)) { vm.clearSelection() } }) else null,
                actions = {
                    if (selecting) {
                        ActionIcon(Icons.Rounded.SelectAll, stringResource(R.string.action_select_all)) { vm.toggleAll() }
                    } else {
                        if (ui.all > 0 && !searching) {
                            ActionIcon(Icons.Rounded.Search, stringResource(R.string.list_search)) {
                                searching = true
                                scope.launch { list.scrollToItem(0) }
                            }
                        }
                        Box {
                            ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more)) { menu = true }
                            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                                @Composable
                                fun entry(label: Int, act: () -> Unit) = DropdownMenuItem(text = { Text(stringResource(label)) }, onClick = {
                                    menu = false
                                    act()
                                })
                                entry(R.string.action_pause_all) { vm.pauseAll() }
                                entry(R.string.action_resume_all) { vm.resumeAll() }
                                entry(R.string.queues_title, nav.queues)
                                entry(R.string.add_several_title, nav.addSeveral)
                                entry(R.string.action_clear_finished) {
                                    val first = ui.entries.firstOrNull { it is Entry.Download && it.finished }?.title.orEmpty()
                                    vm.clearFinished()?.let { (n, back) -> sayGone(n, first, back) }
                                }
                            }
                        }
                    }
                },
            ) {
                if (searching) {
                    item(key = "search", contentType = "search") { ListSearch(ui.query, vm::search, ::closeSearch, Modifier.animateItem()) }
                } else {
                    // The night band first: what moves, how much is left, the one action that fits.
                    if (ui.all > 0) {
                        item(key = "now", contentType = "now") {
                            NowPanel(
                                ui, fmt, onPauseAll = { vm.pauseAll() }, onResumeAll = { vm.resumeAll() }, modifier = Modifier.animateItem(),
                                onStartQueue = { ui.next?.let { vm.startQueue(it.queue) } }, onQueue = nav.queues, onSpace = { SystemPages.storage(context) },
                            )
                        }
                    }
                    if (setup) {
                        item(key = "setup", contentType = "setup") {
                            SetupCard(Modifier.animateItem(), onPair = nav.pair, onHide = { scope.launch { g.settings.setSetupHidden(true) } })
                        }
                    }
                    phoneBanners(banners, onAdd = nav.add, openSettings = nav.settings)
                    if (waitingForWifi) item(key = "wifi") { WifiCard { vm.allowMobileData() } }
                    if (batterySaver) item(key = "saver") { SaverCard() }
                }
                if (ui.all > 0) item(key = "filters") { ListChips(ui, vm::show, { sorting = true }) }
                if (!ui.loaded) {
                    if (slowRead) items(LOADING_ROWS, key = { "loading-$it" }) { i -> CardSegment(i, LOADING_ROWS, Modifier.animateItem()) { SkeletonRow() } }
                } else if (ui.entries.isEmpty()) {
                    item(key = "empty") { ListEmpty(ui, nav.add) }
                }
                // By the day they were added (a row never changes day as it lives, so finishing moves
                // nothing); in another order, as one list.
                val groups = if (ui.sort == ListSort.ADDED) byDay(ui.entries) else listOf(-1 to ui.entries).filter { it.second.isNotEmpty() }
                groups.forEach { (day, group) ->
                    item(key = "day-$day", contentType = "day") {
                        SectionHeader(if (day < 0) sortHeading(ui.sort) else dayName(day), Modifier.animateItem())
                    }
                    itemsIndexed(group, key = { _, e -> e.key }, contentType = { _, e -> e::class }) { i, e ->
                        val isSelected = e.key in selected
                        CardSegment(i, group.size, Modifier.animateItem()) {
                            // Swiped toward the end: its own button's action; toward the start: off the list, with Undo.
                            SwipeRow(
                                toEnd = swipeToEnd(e) { vm.toggleRun(e) },
                                toStart = SwipeAction(stringResource(R.string.action_remove), Icons.Rounded.DeleteOutline, Ddm.colors.bad, leaves = true) {
                                    vm.remove(listOf(e), deleteFile = false)
                                },
                                enabled = !selecting,
                            ) {
                                Box(
                                    Modifier
                                        .fillMaxWidth()
                                        // Its height kept as it lives (a line that wraps, a bar gone when done).
                                        .neverShrink(e.key)
                                        .background(if (isSelected) Ddm.colors.accentSoft else Color.Transparent)
                                        .combinedClickable(
                                            onClick = {
                                                when {
                                                    selecting -> vm.toggle(e.key)
                                                    e is Entry.Torrent -> nav.torrent(e.t.hash)
                                                    e !is Entry.Download -> Unit
                                                    wide -> pane = e.d.id
                                                    e.finished -> sheet = e.d.id
                                                    else -> nav.download(e.d.id)
                                                }
                                            },
                                            onLongClick = {
                                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                                vm.toggle(e.key)
                                            },
                                        )
                                        .padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                                ) {
                                    when (e) {
                                        is Entry.Download -> DownloadRow(
                                            e, fmt, vm::problemText, isSelected,
                                            from = e.d.computerId?.let { id -> computers.firstOrNull { it.caSha256 == id }?.name },
                                            via = e.d.computerId?.let { computerStates[it]?.via }?.let(vias::get),
                                            queue = e.d.queueId?.let(rests::get),
                                            onOpen = { vm.open(context, e.d) },
                                        ) { vm.toggleRun(e) }
                                        is Entry.Torrent -> TorrentRow(e, fmt, isSelected) { vm.toggleRun(e) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // The selection's actions take the tab bar's place as it steps aside, in the same motion.
            AnimatedVisibility(
                visible = selecting,
                enter = fadeIn() + slideInVertically { it / 2 },
                exit = fadeOut() + slideOutVertically { it / 2 },
                modifier = Modifier.align(Alignment.BottomCenter),
            ) {
                val chosen = heldWhile(!selecting, ui.entries.filter { it.key in selected })
                ActionCapsule(
                    selectionActions(
                        chosen,
                        onPause = { vm.forSelection { if (it.stage == Stage.RUNNING || it.stage == Stage.WAITING) vm.pause(it) } },
                        onResume = { vm.forSelection { if (it.stage == Stage.PAUSED || it.stage == Stage.FAILED) vm.resume(it) } },
                        onQueue = {
                            asks.queue(chosen.mapNotNull { (it as? Entry.Download)?.d?.takeIf { d -> d.computerId == null && d.state != DownloadState.DONE } })
                            vm.clearSelection()
                        },
                        onShare = {
                            vm.share(context, chosen.mapNotNull { (it as? Entry.Download)?.d })
                            vm.clearSelection()
                        },
                        onMore = {
                            (chosen.singleOrNull() as? Entry.Download)?.let { sheet = it.d.id }
                            vm.clearSelection()
                        },
                        onRemove = {
                            asks.remove(chosen)
                            vm.clearSelection()
                        },
                    ),
                )
            }
            SnackHost(snacks, Modifier.align(Alignment.BottomCenter), above = FloatingBarActionSpace - 12.dp)
        }

        val beside = pane?.let { rememberDownload(it, vm) { pane = null } }
        if (wide && beside != null) {
            DetailsPane(onClose = { pane = null }) {
                DownloadDetails(beside, fmt, rememberFacts(beside, vm, fmt), acts, nav.page)
                SoftButton(stringResource(R.string.action_more), Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp), icon = Icons.Rounded.MoreVert) { sheet = beside.d.id }
            }
        }
    }

    sheet?.let { id ->
        rememberDownload(id, vm) { sheet = null }?.let { e ->
            DownloadSheet(
                e, fmt, rememberFacts(e, vm, fmt).line, acts, onDismiss = { sheet = null },
                onDetails = if (wide && pane == id) null else ({ if (wide) pane = id else nav.download(id) }),
            )
        }
    }
    if (sorting) SortDialog(ui.sort, ui.reversed, onDismiss = { sorting = false }) { by, reversed -> vm.order(by, reversed) }
    if (keepRunning) KeepRunningSheet(onDismiss = { keepRunning = false })
}

/** Download [id] as it is now, whatever the list shows; [onGone] once it has left it. */
@Composable
private fun rememberDownload(id: Long, vm: PhoneViewModel, onGone: () -> Unit): Entry.Download? {
    val read by remember(id) { vm.entry(id) }.collectAsStateWithLifecycle(null)
    val gone = read != null && read?.e == null
    LaunchedEffect(gone) { if (gone) onGone() }
    return read?.e
}

/** What a queue that rests says in its downloads' rows: "Night starts at 01:00", "Night is stopped"; null while it runs. */
internal fun restWords(q: QueueEntity, s: Standing, context: android.content.Context, fmt: Formats): String? = when (s) {
    is Standing.Open -> null
    is Standing.Closed -> s.opens?.let { NextUp(q, it, 0).words(context, fmt) }
    is Standing.Stopped -> context.getString(R.string.queue_is_stopped, q.label(context))
}

@Composable
private fun dayName(day: Int): String = stringResource(
    when (day) {
        0 -> R.string.day_today
        1 -> R.string.day_yesterday
        else -> R.string.day_earlier
    },
)

/** The actions that fit the rows [chosen], Remove always the last. */
@Composable
internal fun selectionActions(
    chosen: List<Entry>,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onQueue: () -> Unit,
    onShare: () -> Unit,
    onMore: () -> Unit,
    onRemove: () -> Unit,
): List<BarAction> {
    val one = chosen.singleOrNull()
    return listOfNotNull(
        if (chosen.any { it.stage == Stage.RUNNING || it.stage == Stage.WAITING }) BarAction(stringResource(R.string.action_pause), Icons.Rounded.Pause, onClick = onPause) else null,
        if (chosen.any { it.stage == Stage.PAUSED || it.stage == Stage.FAILED }) BarAction(stringResource(R.string.action_resume), Icons.Rounded.PlayArrow, onClick = onResume) else null,
        if (one == null && chosen.any { it is Entry.Download && it.d.computerId == null && !it.finished }) BarAction(stringResource(R.string.action_queue), Icons.Rounded.Schedule, onClick = onQueue) else null,
        if (chosen.isNotEmpty() && chosen.all { it is Entry.Download && it.finished }) BarAction(stringResource(R.string.action_share), Icons.Rounded.Share, onClick = onShare) else null,
        if (one is Entry.Download) BarAction(stringResource(R.string.action_more), Icons.Rounded.MoreVert, onClick = onMore) else null,
        BarAction(stringResource(R.string.action_remove), Icons.Rounded.DeleteOutline, onClick = onRemove),
    )
}

/** Nothing to show: nothing downloaded yet, nothing under the chip, or nothing the search finds. */
@Composable
internal fun ListEmpty(ui: PhoneUi, onAdd: () -> Unit) {
    val (title, text) = when {
        ui.all == 0 -> R.string.empty_phone_title to R.string.empty_phone_text
        ui.query.isNotBlank() -> R.string.empty_search_title to R.string.empty_search_text
        else -> R.string.empty_filter_title to R.string.empty_filter_text
    }
    EmptyState(
        title = stringResource(title),
        text = stringResource(text),
        scene = if (ui.all == 0) Scene.PHONE else Scene.SEARCH,
        action = if (ui.all == 0) ({ PillButton(stringResource(R.string.action_add_download), onClick = onAdd) }) else null,
    )
}

@Composable
private fun LazyItemScope.WifiCard(onMobile: () -> Unit) = Card(Modifier.animateItem()) {
    OneRow(
        title = stringResource(R.string.banner_wifi_title),
        summary = stringResource(R.string.banner_wifi_text),
        leading = { IconBadge(Icons.Rounded.Wifi, Ddm.colors.warn) },
        trailing = { Text(stringResource(R.string.action_use_mobile_data), color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge) },
        onClick = onMobile,
    )
}

@Composable
private fun LazyItemScope.SaverCard() = Card(Modifier.animateItem()) {
    OneRow(
        title = stringResource(R.string.banner_saver_title),
        summary = stringResource(R.string.banner_saver_text),
        leading = { IconBadge(Icons.Rounded.BatterySaver, Ddm.colors.good) },
    )
}

/** What a row does swiped toward the end: what its own button does (pause, resume, save, retry), if anything. */
@Composable
private fun swipeToEnd(e: Entry, act: () -> Unit): SwipeAction? {
    val c = Ddm.colors
    fun of(label: Int, icon: ImageVector, color: Color) = Triple(label, icon, color)
    val look = when (e) {
        is Entry.Download -> when (e.d.state) {
            DownloadState.RUNNING, DownloadState.QUEUED, DownloadState.WAITING -> of(R.string.action_pause, Icons.Rounded.Pause, c.accent)
            DownloadState.PAUSED -> if (e.d.error == Receiving.CONFIRM) of(R.string.action_save, Icons.Rounded.Download, c.accent)
            else of(R.string.action_resume, Icons.Rounded.PlayArrow, c.good)
            DownloadState.ERROR -> of(R.string.action_retry, Icons.Rounded.Refresh, c.accent)
            DownloadState.DONE -> null
        }
        is Entry.Torrent -> when (e.t.phase) {
            TorrentPhase.PAUSED, TorrentPhase.ERROR -> of(R.string.action_resume, Icons.Rounded.PlayArrow, c.good)
            TorrentPhase.COMPLETE, TorrentPhase.MOVING -> null
            else -> of(R.string.action_pause, Icons.Rounded.Pause, c.accent)
        }
    } ?: return null
    return SwipeAction(stringResource(look.first), look.second, look.third, onSwipe = act)
}

/**
 * The card to finish setting up: pairing skipped at the first start is one tap away, until it is
 * done or hidden (the Computers tab always offers it).
 */
@Composable
fun SetupCard(modifier: Modifier = Modifier, onPair: () -> Unit, onHide: () -> Unit) {
    Card(modifier.testTag("setup-card")) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp), verticalAlignment = Alignment.Top) {
            CometScene(Scene.COMPUTER, size = 64.dp)
            Spacer(Modifier.size(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(R.string.setup_title), style = MaterialTheme.typography.titleMedium)
                Text(stringResource(R.string.setup_text), style = MaterialTheme.typography.bodySmall)
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            SoftButton(stringResource(R.string.action_hide), onClick = onHide)
            PillButton(stringResource(R.string.action_pair), icon = Icons.Rounded.QrCodeScanner, onClick = onPair)
        }
    }
}
