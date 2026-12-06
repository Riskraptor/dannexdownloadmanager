package ke.co.kavangi.dannex.ui.computers

import android.widget.Toast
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.flow.first
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.player.Media
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.remote.DownloadInfo
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.Status
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.linkText
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.DdmSwitch
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Bone
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SkeletonFigures
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.phone.AddSheet
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.phone.RowButton
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.settled
import ke.co.kavangi.dannex.ui.theme.Ddm

/** How many download rows' shapes show while a computer's first list comes. */
private const val LOADING_ROWS = 4

/** The status as DDM's own list shows it (the desktop's words). */
@Composable
fun statusText(status: String): String = when (status) {
    Status.QUEUED -> stringResource(R.string.status_queued)
    Status.DOWNLOADING -> stringResource(R.string.status_downloading)
    Status.STOPPED -> stringResource(R.string.status_stopped)
    Status.COMPLETE -> stringResource(R.string.status_complete)
    Status.ERROR -> stringResource(R.string.status_error)
    else -> status
}

/** One paired computer: its downloads with their progress, its queues, its free space. */
@Composable
fun ComputerScreen(id: String, onBack: () -> Unit, openPair: () -> Unit, openSend: () -> Unit = {}) {
    val g = rememberGraph()
    val vm: ComputerViewModel = viewModel(key = id) { ComputerViewModel(g, id) }
    val s by vm.state.collectAsStateWithLifecycle()
    val filter by vm.filter.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    val context = LocalContext.current
    var menu by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    var unpairing by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var open by remember { mutableStateOf<DownloadInfo?>(null) }
    var removing by remember { mutableStateOf<DownloadInfo?>(null) }
    val problemTexts = mapOf(
        Failure.BUSY to stringResource(R.string.fail_busy),
        Failure.UNREACHABLE to stringResource(R.string.fail_unreachable),
        Failure.NOT_PAIRED to stringResource(R.string.fail_not_paired),
    )
    val couldNot = stringResource(R.string.fail_could_not)
    val savingText = stringResource(R.string.save_to_phone_started)
    val savedBefore = stringResource(R.string.save_to_phone_existing)
    val asks = ke.co.kavangi.dannex.ui.rememberPhoneAsks()
    LaunchedEffect(Unit) {
        vm.problems.collect { f -> Toast.makeText(context, problemTexts[f] ?: couldNot, Toast.LENGTH_SHORT).show() }
    }

    val st = s ?: run {
        LaunchedEffect(Unit) { onBack() }
        return
    }
    val l = st.list
    val lasting = settled(st.link != Link.CONNECTED)
    // Pulled down: this computer asked now, the circle shown until it answers.
    ke.co.kavangi.dannex.ui.oneui.Refreshable(onRefresh = {
        val asked = System.currentTimeMillis()
        g.computers.refresh(id)
        kotlinx.coroutines.withTimeoutOrNull(4_000) {
            g.computers.states.first { m -> (m[id]?.updatedAt ?: Long.MAX_VALUE) >= asked }
        }
    }) {
    LargeTitleScreen(
        title = st.computer.name,
        subtitle = buildList {
            add(linkText(st))
            if (st.link == Link.CONNECTED && l != null) {
                if (l.speed > 0) add(fmt.speed(l.speed))
                l.free?.let { add(stringResource(R.string.free_space, fmt.size(it))) }
            }
        }.joinToString(" · "),
        navigation = { BackButton(onBack) },
        actions = {
            ActionIcon(Icons.Rounded.Add, stringResource(R.string.action_add_download)) { adding = true }
            Box {
                ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more)) { menu = true }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_send_files)) }, onClick = {
                        menu = false
                        openSend()
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_rename)) }, onClick = {
                        menu = false
                        renaming = true
                    })
                    DropdownMenuItem(text = { Text(stringResource(R.string.action_unpair)) }, onClick = {
                        menu = false
                        unpairing = true
                    })
                }
            }
        },
    ) {
        // Where it stands, large: connected with its figures, or away with the fix.
        item(key = "overview") {
            Card(Modifier.animateItem().neverShrink("overview")) {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                    ComputerAvatar(st, 60.dp)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        val (status, tint) = reachText(st)
                        Text(status, style = MaterialTheme.typography.titleMedium, color = tint)
                        if (st.link == Link.OFFLINE) Text(linkText(st), style = MaterialTheme.typography.bodySmall)
                    }
                }
                when {
                    st.link == Link.CONNECTED || (!lasting && l != null) -> ComputerFigures(st, fmt, downloads = 0)
                    !lasting -> SkeletonFigures(Modifier.padding(horizontal = 16.dp))
                    else -> ComputerFix(st, onRetry = { vm.retry() }, onPair = openPair, lasting = lasting)
                }
                Spacer(Modifier.height(16.dp))
            }
        }
        if (l == null) {
            // Its first answer coming: its list's shape (the filters, the downloads), not a blank.
            if (!lasting) {
                item(key = "loading-filters") {
                    Row(Readable.padding(horizontal = 16.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf(48.dp, 92.dp, 64.dp).forEach { w -> Bone(Modifier.width(w).height(32.dp)) }
                    }
                }
                items(LOADING_ROWS, key = { "loading-$it" }) { i ->
                    CardSegment(i, LOADING_ROWS, Modifier.animateItem()) { SkeletonRow() }
                }
            }
            return@LargeTitleScreen
        }
        if (l.queues.isNotEmpty()) {
            item(key = "queues-h") { SectionHeader(stringResource(R.string.queues_title)) }
            item(key = "queues") {
                Card {
                    l.queues.forEach { q ->
                        OneRow(
                            title = q.name,
                            summary = stringResource(if (q.running) R.string.queue_running else R.string.queue_stopped) +
                                " · " + androidx.compose.ui.res.pluralStringResource(R.plurals.items_count, q.ids.size, q.ids.size),
                            trailing = { DdmSwitch(q.running, null) },
                            onClick = { vm.queue(q.name, !q.running) },
                        )
                    }
                }
            }
        }
        item(key = "filters") {
            Row(
                Readable.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                FilterChip(stringResource(R.string.filter_all), filter == ListFilter.ALL) { vm.filter.value = ListFilter.ALL }
                FilterChip(stringResource(R.string.filter_unfinished), filter == ListFilter.UNFINISHED) { vm.filter.value = ListFilter.UNFINISHED }
                FilterChip(stringResource(R.string.filter_done), filter == ListFilter.FINISHED) { vm.filter.value = ListFilter.FINISHED }
            }
        }
        val shown = vm.shown(l.downloads, filter)
        if (shown.isEmpty()) {
            item(key = "empty") { EmptyState(stringResource(R.string.computer_empty_title), stringResource(R.string.computer_empty_text), scene = ke.co.kavangi.dannex.ui.oneui.Scene.COMPUTER) }
        }
        itemsIndexed(shown, key = { _, d -> d.id }) { i, d ->
            CardSegment(i, shown.size, Modifier.animateItem()) {
                Row(
                    // Its height kept as it lives (a line that wraps, a bar gone when done).
                    Modifier.fillMaxWidth().neverShrink(d.id).clickable { open = d }.padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    KindIcon(d.file)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        Text(d.file, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (!d.isDone) {
                            ke.co.kavangi.dannex.ui.oneui.CometProgress(
                                d.size?.takeIf { it > 0 }?.let { d.downloaded.toFloat() / it } ?: if (d.isRunning) null else 0f,
                                flow = when {
                                    d.status == Status.ERROR -> ke.co.kavangi.dannex.ui.oneui.Flow.ERROR
                                    d.isRunning -> ke.co.kavangi.dannex.ui.oneui.Flow.RUNNING
                                    d.status == Status.QUEUED -> ke.co.kavangi.dannex.ui.oneui.Flow.WAITING
                                    else -> ke.co.kavangi.dannex.ui.oneui.Flow.PAUSED
                                },
                                pace = ke.co.kavangi.dannex.ui.phone.paceOf(d.speed),
                            )
                        }
                        Text(
                            remoteLine(d, fmt),
                            style = MaterialTheme.typography.bodySmall,
                            color = if (d.status == Status.ERROR) Ddm.colors.bad else Ddm.colors.textSecondary,
                            maxLines = 2,
                        )
                    }
                    if (!d.isDone) {
                        RowButton(
                            if (d.isRunning) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                            stringResource(if (d.isRunning) R.string.action_pause else R.string.action_start),
                        ) { vm.toggle(d) }
                    }
                }
            }
        }
    }
    }

    if (adding) AddSheet(onDismiss = { adding = false }, openTorrent = {}, initialTarget = id)

    open?.let { d ->
        Sheet(onDismiss = { open = null }) {
            Text(d.file, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 24.dp), maxLines = 3)
            Spacer(Modifier.height(6.dp))
            Text(remoteLine(d, fmt), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary, modifier = Modifier.padding(horizontal = 24.dp))
            d.error?.let { Text(it, color = Ddm.colors.bad, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 24.dp, vertical = 4.dp)) }
            if (d.url.isNotEmpty()) {
                Text(ltr(d.url), style = MaterialTheme.typography.bodySmall, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp))
            }
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (d.isDone && MediaKinds.isPlayable(d.file)) {
                    PillButton(stringResource(R.string.action_play_on_phone), Modifier.weight(1f), icon = Icons.Rounded.PlayCircle) {
                        PlayerActivity.play(context, Media.remote(id, d.id), d.file, remoteNames = l?.downloads?.filter { it.isDone }?.map { it.file })
                        open = null
                    }
                }
                if (d.isDone) {
                    // Saved on the phone: a download of its own here (resumed if the network drops).
                    SoftButton(stringResource(R.string.action_save_to_phone), Modifier.weight(1f), icon = Icons.Rounded.Download) {
                        open = null
                        asks {
                            vm.saveToPhone(d) { a ->
                                Toast.makeText(context, if (a is ke.co.kavangi.dannex.downloads.Added.Existing) savedBefore else savingText, Toast.LENGTH_SHORT).show()
                            }
                        }
                    }
                } else {
                    PillButton(
                        stringResource(if (d.isRunning) R.string.action_pause else R.string.action_start),
                        Modifier.weight(1f),
                        icon = if (d.isRunning) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    ) {
                        vm.toggle(d)
                        open = null
                    }
                    // A video still downloading on the computer plays as far as it has come.
                    if (d.isRunning && MediaKinds.isPlayable(d.file)) {
                        SoftButton(stringResource(R.string.action_play), Modifier.weight(1f), icon = Icons.Rounded.PlayCircle) {
                            PlayerActivity.play(context, Media.remote(id, d.id), d.file)
                            open = null
                        }
                    }
                }
                SoftButton(stringResource(R.string.action_remove), Modifier.weight(1f), icon = Icons.Rounded.DeleteOutline) {
                    removing = d
                    open = null
                }
            }
        }
    }

    removing?.let { d ->
        var alsoFile by remember { mutableStateOf(false) }
        OneDialog(
            onDismiss = { removing = null },
            title = stringResource(R.string.remove_one_title, d.file),
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel)) { removing = null },
                DialogButton(stringResource(if (alsoFile) R.string.action_delete else R.string.action_remove), destructive = alsoFile) {
                    vm.remove(d, alsoFile)
                    removing = null
                },
            ),
        ) {
            Row(Modifier.fillMaxWidth().clickable { alsoFile = !alsoFile }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(
                    checked = alsoFile,
                    onCheckedChange = { alsoFile = it },
                    colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                )
                Text(stringResource(R.string.delete_file_on_computer), style = MaterialTheme.typography.bodyLarge)
            }
        }
    }

    if (renaming) {
        var name by remember { mutableStateOf(st.computer.name) }
        OneDialog(
            onDismiss = { renaming = false },
            title = stringResource(R.string.rename_title),
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel)) { renaming = false },
                DialogButton(stringResource(R.string.action_save)) {
                    vm.rename(name)
                    renaming = false
                },
            ),
        ) {
            OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true, modifier = Modifier.fillMaxWidth())
        }
    }

    if (unpairing) {
        OneDialog(
            onDismiss = { unpairing = false },
            title = stringResource(R.string.unpair_title, st.computer.name),
            text = stringResource(R.string.unpair_text),
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel)) { unpairing = false },
                DialogButton(stringResource(R.string.action_unpair), destructive = true) {
                    unpairing = false
                    vm.unpair(onBack)
                },
            ),
        )
    }
}

@Composable
private fun remoteLine(d: DownloadInfo, fmt: ke.co.kavangi.dannex.core.Formats): String {
    val size = d.size ?: -1
    return buildList {
        add(statusText(d.status))
        if (d.isDone) add(fmt.size(if (size > 0) size else d.downloaded))
        else if (size > 0) {
            add(fmt.percent(d.downloaded, size))
            add(stringResource(R.string.done_of, fmt.size(d.downloaded), fmt.size(size)))
        } else if (d.downloaded > 0) add(fmt.size(d.downloaded))
        if (d.isRunning && d.speed > 0) {
            add(fmt.speed(d.speed))
            fmt.timeLeft(size, d.downloaded, d.speed)?.let { add(it) }
        }
    }.joinToString(" · ")
}

/** Shown when an action couldn't be done (kept for TalkBack's announcement too). */
@Composable
fun FailureLine(f: Failure) = Text(failureText(f), color = Ddm.colors.bad, style = MaterialTheme.typography.bodySmall)
