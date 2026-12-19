package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.BatterySaver
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.ui.oneui.ActionCapsule
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BarAction
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.heldWhile
import ke.co.kavangi.dannex.ui.oneui.settled
import kotlinx.coroutines.launch
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.Width
import ke.co.kavangi.dannex.ui.windowWidth
import ke.co.kavangi.dannex.ui.oneui.DetailsPane
import ke.co.kavangi.dannex.ui.theme.Ddm
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.size

/** How many download rows' shapes show while the lists are read. */
private const val LOADING_ROWS = 4

/** The Phone tab: downloads and torrents on this phone, the running ones first in mind. */
@Composable
fun PhoneScreen(
    focus: Long?,
    onFocused: () -> Unit,
    openTorrent: (String) -> Unit,
    onAdd: () -> Unit,
    openSettings: () -> Unit,
    openPair: () -> Unit = {},
) {
    val g = rememberGraph()
    val vm: PhoneViewModel = viewModel { PhoneViewModel(g) }
    val ui by vm.ui.collectAsStateWithLifecycle()
    val selected by vm.selected.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val computerStates by g.computers.states.collectAsStateWithLifecycle()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val viaHome = stringResource(R.string.via_home)
    val viaDirect = stringResource(R.string.via_direct)
    val viaRelay = stringResource(R.string.via_relay)
    fun viaOf(id: String?): String? = when (id?.let { computerStates[it] }?.via) {
        ke.co.kavangi.dannex.remote.Via.HOME -> viaHome
        ke.co.kavangi.dannex.remote.Via.ANYWHERE_DIRECT -> viaDirect
        ke.co.kavangi.dannex.remote.Via.ANYWHERE_RELAYED -> viaRelay
        null -> null
    }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    // Pairing skipped at the first start: a card to come back to it (not for a moment while the
    // computers are read: settled).
    val setup = settled(computers.isEmpty() && settings.welcomeDone && !settings.setupHidden, 900) && selected.isEmpty()
    val fmt = rememberFormats()
    val context = LocalContext.current
    val list = rememberLazyListState()
    var details by rememberSaveable { mutableStateOf<Long?>(null) }
    var removing by remember { mutableStateOf<List<Entry>?>(null) }
    var menu by remember { mutableStateOf(false) }
    var keepRunning by rememberSaveable { mutableStateOf(false) }
    val snacks = ke.co.kavangi.dannex.ui.oneui.rememberSnackState()
    val haptics = androidx.compose.ui.platform.LocalHapticFeedback.current
    val selecting = selected.isNotEmpty()
    // While rows are ticked, nothing new comes in above them: the notices wait for the
    // selection to close (the rows themselves are held by the view model).
    val banners = heldWhile(selecting, rememberBanners(hasItems = ui.all > 0, showHow = { keepRunning = true }))
    val waitingForWifi = heldWhile(selecting, ui.waitingForWifi)
    val waitingForSchedule = heldWhile(selecting, ui.waitingForSchedule)
    val batterySaver = heldWhile(selecting, ui.batterySaver)
    // A selection's actions take the bottom: the tab bar steps aside meanwhile.
    val barHidden = ke.co.kavangi.dannex.ui.LocalTabBarHidden.current
    LaunchedEffect(selected.isNotEmpty()) { barHidden?.value = selected.isNotEmpty() }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { barHidden?.value = false } }
    // Back leaves the selection first.
    androidx.activity.compose.BackHandler(enabled = selected.isNotEmpty()) { vm.clearSelection() }

    LaunchedEffect(focus) {
        if (focus != null) {
            details = focus
            onFocused()
        }
    }

    val subtitle = when {
        ui.running > 0 -> pluralStringResource(R.plurals.running_count, ui.running, ui.running) + " · " + fmt.speed(ui.speed)
        ui.all > 0 -> pluralStringResource(R.plurals.items_count, ui.all, ui.all)
        !ui.loaded -> null
        else -> stringResource(R.string.phone_subtitle_empty)
    }
    // The lists not read yet (the app's first moments): their rows' shapes if it lasts, never
    // "Nothing downloading" for a moment.
    val slowRead = settled(!ui.loaded, afterMs = 250)

    // Wide screens (tablets, unfolded phones, landscape): the details beside the list.
    val wide = windowWidth() == Width.EXPANDED
    val shown = details?.let { id -> ui.entries.firstOrNull { it is Entry.Download && it.d.id == id } as? Entry.Download }
    Row(Modifier.fillMaxSize()) {
    Box(Modifier.weight(1f).fillMaxSize()) {
        LargeTitleScreen(
            title = if (selected.isEmpty()) stringResource(R.string.phone_title) else
                pluralStringResource(R.plurals.selected_count, selected.size, selected.size),
            subtitle = if (selected.isEmpty()) subtitle else null,
            state = list,
            // The same room at the bottom whether the tab bar or a selection's actions float
            // there (both over the list): the list doesn't resize when the first row is ticked.
            bottomSpace = ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace,
            // Still a tab while selecting: its large title stays (a sub-screen's small header
            // would move every row up).
            subScreen = false,
            navigation = if (selected.isNotEmpty()) {
                { ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_cancel_selection)) { vm.clearSelection() } }
            } else {
                null
            },
            actions = {
                if (selected.isEmpty()) {
                    Box {
                        ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more)) { menu = true }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.action_pause_all)) }, onClick = {
                                menu = false
                                vm.pauseAll()
                            })
                            DropdownMenuItem(text = { Text(stringResource(R.string.action_resume_all)) }, onClick = {
                                menu = false
                                vm.resumeAll()
                            })
                            DropdownMenuItem(text = { Text(stringResource(R.string.action_clear_finished)) }, onClick = {
                                menu = false
                                vm.clearFinished()
                            })
                        }
                    }
                }
            },
        ) {
            // The night band first: what moves, how much is left, the one action that fits.
            if (ui.all > 0) {
                item(key = "now", contentType = "now") {
                    NowPanel(ui, fmt, onPauseAll = vm::pauseAll, onResumeAll = vm::resumeAll, modifier = Modifier.animateItem())
                }
            }
            if (setup) {
                item(key = "setup", contentType = "setup") {
                    SetupCard(Modifier.animateItem(), onPair = openPair, onHide = { scope.launch { g.settings.setSetupHidden(true) } })
                }
            }
            phoneBanners(banners, onAdd = onAdd, openSettings = openSettings)
            if (waitingForWifi) {
                item(key = "wifi") {
                    Card(Modifier.animateItem()) {
                        OneRow(
                            title = stringResource(R.string.banner_wifi_title),
                            summary = stringResource(R.string.banner_wifi_text),
                            leading = { IconBadge(Icons.Rounded.Wifi, Ddm.colors.warn) },
                            trailing = { Text(stringResource(R.string.action_use_mobile_data), color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge) },
                            onClick = { vm.allowMobileData() },
                        )
                    }
                }
            }
            waitingForSchedule?.let { start ->
                item(key = "schedule") {
                    val at = rememberFormats().timeOfDay(start)
                    Card(Modifier.animateItem()) {
                        OneRow(
                            title = stringResource(R.string.banner_schedule_title, at),
                            summary = stringResource(R.string.banner_schedule_text),
                            leading = { IconBadge(Icons.Rounded.Schedule, Ddm.colors.accent) },
                            trailing = { Text(stringResource(R.string.action_start_now), color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge) },
                            onClick = { vm.startDespiteSchedule() },
                        )
                    }
                }
            }
            if (batterySaver) {
                item(key = "saver") {
                    Card(Modifier.animateItem()) {
                        OneRow(
                            title = stringResource(R.string.banner_saver_title),
                            summary = stringResource(R.string.banner_saver_text),
                            leading = { IconBadge(Icons.Rounded.BatterySaver, Ddm.colors.good) },
                        )
                    }
                }
            }
            if (ui.all > 0) {
                item(key = "filters") {
                    Row(
                        Readable.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        FilterChip(stringResource(R.string.filter_all), ui.filter == Filter.ALL) { vm.filter.value = Filter.ALL }
                        FilterChip(stringResource(R.string.filter_active), ui.filter == Filter.ACTIVE) { vm.filter.value = Filter.ACTIVE }
                        FilterChip(stringResource(R.string.filter_done), ui.filter == Filter.DONE) { vm.filter.value = Filter.DONE }
                        FilterChip(stringResource(R.string.filter_torrents), ui.filter == Filter.TORRENTS) { vm.filter.value = Filter.TORRENTS }
                        // The kinds of files there are, as the desktop's categories.
                        listOf(
                            Triple(Filter.VIDEOS, R.string.filter_videos, setOf(MediaKinds.Kind.VIDEO)),
                            Triple(Filter.MUSIC, R.string.filter_music, setOf(MediaKinds.Kind.AUDIO)),
                            Triple(Filter.APPS, R.string.filter_apps, setOf(MediaKinds.Kind.APP)),
                            Triple(Filter.DOCUMENTS, R.string.filter_documents, setOf(MediaKinds.Kind.DOCUMENT, MediaKinds.Kind.ARCHIVE, MediaKinds.Kind.IMAGE)),
                        ).forEach { (f, label, kinds) ->
                            if (ui.filter == f || ui.kinds.any { it in kinds }) {
                                FilterChip(stringResource(label), ui.filter == f) { vm.filter.value = f }
                            }
                        }
                    }
                }
            }
            if (!ui.loaded) {
                if (slowRead) {
                    items(LOADING_ROWS, key = { "loading-$it" }) { i ->
                        CardSegment(i, LOADING_ROWS, Modifier.animateItem()) { ke.co.kavangi.dannex.ui.oneui.SkeletonRow() }
                    }
                }
            } else if (ui.entries.isEmpty()) {
                item(key = "empty") {
                    EmptyState(
                        title = stringResource(if (ui.all == 0) R.string.empty_phone_title else R.string.empty_filter_title),
                        text = stringResource(if (ui.all == 0) R.string.empty_phone_text else R.string.empty_filter_text),
                        scene = if (ui.all == 0) ke.co.kavangi.dannex.ui.oneui.Scene.PHONE else ke.co.kavangi.dannex.ui.oneui.Scene.SEARCH,
                        action = if (ui.all == 0) {
                            { PillButton(stringResource(R.string.action_add_download), onClick = onAdd) }
                        } else {
                            null
                        },
                    )
                }
            }
            // By the day they were added (a row never changes day as it lives, so finishing moves nothing).
            byDay(ui.entries).forEach { (day, group) ->
            item(key = "day-$day", contentType = "day") {
                SectionHeader(
                    stringResource(
                        when (day) {
                            0 -> R.string.day_today
                            1 -> R.string.day_yesterday
                            else -> R.string.day_earlier
                        },
                    ),
                    Modifier.animateItem(),
                )
            }
            itemsIndexed(group, key = { _, e -> e.key }, contentType = { _, e -> e::class }) { i, e ->
                val isSelected = e.key in selected
                CardSegment(i, group.size, Modifier.animateItem()) {
                    // Swiped toward the end: its own button's action; toward the start: off the list, with Undo.
                    val removedText = stringResource(R.string.swipe_removed, e.title)
                    val undo = stringResource(R.string.action_undo)
                    ke.co.kavangi.dannex.ui.oneui.SwipeRow(
                        toEnd = swipeToEnd(e) { vm.toggleRun(e) },
                        toStart = ke.co.kavangi.dannex.ui.oneui.SwipeAction(stringResource(R.string.action_remove), Icons.Rounded.DeleteOutline, Ddm.colors.bad, leaves = true) {
                            vm.swipeAway(e)
                            snacks.show(removedText, undo) { vm.undoSwipe(e.key) }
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
                                    if (selected.isNotEmpty()) vm.toggle(e.key)
                                    else when (e) {
                                        is Entry.Download -> details = e.d.id
                                        is Entry.Torrent -> openTorrent(e.t.hash)
                                    }
                                },
                                onLongClick = {
                                    haptics.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.LongPress)
                                    vm.toggle(e.key)
                                },
                            )
                            .padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                    ) {
                        when (e) {
                            is Entry.Download -> DownloadRow(
                                e, fmt, vm::problemText, isSelected,
                                from = e.d.computerId?.let { id -> computers.firstOrNull { it.caSha256 == id }?.name },
                                via = viaOf(e.d.computerId),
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
        androidx.compose.animation.AnimatedVisibility(
            visible = selecting,
            enter = androidx.compose.animation.fadeIn() + androidx.compose.animation.slideInVertically { it / 2 },
            exit = androidx.compose.animation.fadeOut() + androidx.compose.animation.slideOutVertically { it / 2 },
            modifier = Modifier.align(Alignment.BottomCenter),
        ) {
            ActionCapsule(
                listOf(
                    BarAction(stringResource(R.string.action_pause), Icons.Rounded.Pause) { vm.forSelection { vm.pause(it) } },
                    BarAction(stringResource(R.string.action_resume), Icons.Rounded.PlayArrow) { vm.forSelection { vm.resume(it) } },
                    BarAction(stringResource(R.string.action_delete), Icons.Rounded.DeleteOutline) {
                        removing = ui.entries.filter { it.key in selected }
                    },
                ),
            )
        }
        ke.co.kavangi.dannex.ui.oneui.SnackHost(snacks, Modifier.align(Alignment.BottomCenter), above = ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace - 12.dp)
    }

    if (wide && shown != null) {
        DetailsPane(onClose = { details = null }) {
            DownloadDetails(
                e = shown,
                fmt = fmt,
                vm = vm,
                from = shown.d.computerId?.let { cid -> computers.firstOrNull { it.caSha256 == cid }?.name },
                onDismiss = { details = null },
                onRemove = {
                    details = null
                    removing = listOf(shown)
                },
                context = context,
            )
        }
    }
    }

    if (!wide) details?.let { id ->
        val e = ui.entries.firstOrNull { it is Entry.Download && it.d.id == id } as? Entry.Download
        if (e == null) {
            details = null
        } else {
            DownloadSheet(
                e = e,
                fmt = fmt,
                vm = vm,
                from = e.d.computerId?.let { cid -> computers.firstOrNull { it.caSha256 == cid }?.name },
                onDismiss = { details = null },
                onRemove = {
                    details = null
                    removing = listOf(e)
                },
                context = context,
            )
        }
    }

    if (keepRunning) KeepRunningSheet(onDismiss = { keepRunning = false })

    removing?.let { entries ->
        var alsoFile by remember { mutableStateOf(false) }
        val anyDone = entries.any { (it is Entry.Download && it.finished) || (it is Entry.Torrent && it.t.done > 0) }
        OneDialog(
            onDismiss = { removing = null },
            title = if (entries.size == 1) stringResource(R.string.remove_one_title, entries.first().let { if (it is Entry.Download) it.d.fileName else (it as Entry.Torrent).t.name })
            else pluralStringResource(R.plurals.remove_many_title, entries.size, entries.size),
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel)) { removing = null },
                DialogButton(stringResource(if (alsoFile) R.string.action_delete else R.string.action_remove), destructive = alsoFile) {
                    entries.forEach { vm.remove(it, alsoFile) }
                    vm.clearSelection()
                    removing = null
                },
            ),
        ) {
            if (anyDone) {
                Row(
                    Modifier.fillMaxWidth().clickable { alsoFile = !alsoFile }.padding(vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(
                        checked = alsoFile,
                        onCheckedChange = { alsoFile = it },
                        colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                    )
                    Text(stringResource(R.string.delete_file_too), style = MaterialTheme.typography.bodyLarge)
                }
            } else {
                Text(stringResource(R.string.remove_unfinished_text), style = MaterialTheme.typography.bodyLarge, color = Ddm.colors.textSecondary)
            }
        }
    }
}


/**
 * [entries] (newest first) by the day they were added: 0 today, 1 yesterday, 2 earlier, in that
 * order. A row's day never changes while it lives, so nothing moves between groups.
 */
internal fun byDay(entries: List<Entry>, now: Long = System.currentTimeMillis()): List<Pair<Int, List<Entry>>> {
    val cal = java.util.Calendar.getInstance().apply {
        timeInMillis = now
        set(java.util.Calendar.HOUR_OF_DAY, 0)
        set(java.util.Calendar.MINUTE, 0)
        set(java.util.Calendar.SECOND, 0)
        set(java.util.Calendar.MILLISECOND, 0)
    }
    val today = cal.timeInMillis
    cal.add(java.util.Calendar.DAY_OF_YEAR, -1)
    val yesterday = cal.timeInMillis
    return entries.groupBy { e ->
        when {
            e.addedAt >= today -> 0
            e.addedAt >= yesterday -> 1
            else -> 2
        }
    }.toSortedMap().map { it.key to it.value }
}

/** What a row does swiped toward the end: what its own button does (pause, resume, save, retry), if anything. */
@Composable
private fun swipeToEnd(e: Entry, act: () -> Unit): ke.co.kavangi.dannex.ui.oneui.SwipeAction? {
    val c = Ddm.colors
    fun of(label: Int, icon: androidx.compose.ui.graphics.vector.ImageVector, color: Color) = Triple(label, icon, color)
    val look = when (e) {
        is Entry.Download -> when (e.d.state) {
            DownloadState.RUNNING, DownloadState.QUEUED, DownloadState.WAITING -> of(R.string.action_pause, Icons.Rounded.Pause, c.accent)
            DownloadState.PAUSED -> if (e.d.error == ke.co.kavangi.dannex.downloads.Receiving.CONFIRM) of(R.string.action_save, androidx.compose.material.icons.Icons.Rounded.Download, c.accent)
            else of(R.string.action_resume, Icons.Rounded.PlayArrow, c.good)
            DownloadState.ERROR -> of(R.string.action_retry, androidx.compose.material.icons.Icons.Rounded.Refresh, c.accent)
            DownloadState.DONE -> null
        }
        is Entry.Torrent -> when (e.t.phase) {
            TorrentPhase.PAUSED, TorrentPhase.ERROR -> of(R.string.action_resume, Icons.Rounded.PlayArrow, c.good)
            TorrentPhase.COMPLETE, TorrentPhase.MOVING -> null
            else -> of(R.string.action_pause, Icons.Rounded.Pause, c.accent)
        }
    } ?: return null
    return ke.co.kavangi.dannex.ui.oneui.SwipeAction(stringResource(look.first), look.second, look.third, onSwipe = act)
}

/**
 * The card to finish setting up: pairing skipped at the first start is one tap away, until it is
 * done or hidden (the Computers tab always offers it).
 */
@Composable
fun SetupCard(modifier: Modifier = Modifier, onPair: () -> Unit, onHide: () -> Unit) {
    Card(modifier.testTag("setup-card")) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp), verticalAlignment = Alignment.Top) {
            ke.co.kavangi.dannex.ui.oneui.CometScene(ke.co.kavangi.dannex.ui.oneui.Scene.COMPUTER, size = 64.dp)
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
            ke.co.kavangi.dannex.ui.oneui.SoftButton(stringResource(R.string.action_hide), onClick = onHide)
            PillButton(stringResource(R.string.action_pair), icon = androidx.compose.material.icons.Icons.Rounded.QrCodeScanner, onClick = onPair)
        }
    }
}
