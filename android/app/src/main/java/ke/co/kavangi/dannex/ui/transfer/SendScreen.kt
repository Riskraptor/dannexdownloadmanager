package ke.co.kavangi.dannex.ui.transfer

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.transfer.SendFlow
import ke.co.kavangi.dannex.ui.computers.Reach
import ke.co.kavangi.dannex.ui.computers.awayNow
import ke.co.kavangi.dannex.ui.computers.lastSeenText
import ke.co.kavangi.dannex.ui.computers.reachOf
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.StageTrack
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.phone.RowButton
import ke.co.kavangi.dannex.ui.phone.paceOf
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.share.TargetList
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch

/**
 * Send files from this phone to a computer, as one flow: where to (each computer saying where it
 * stands), what (photos and videos, files, a folder), a word first when the computer is away
 * (send when it's back, or not), then the outbox: each file's way as stops on a line, with what
 * can be done to it (pause, go on, send to another computer, cancel, retry with the reason).
 */
@Composable
fun SendScreen(computer: String?, onBack: () -> Unit, openPair: () -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val uploads by g.uploads.items.collectAsStateWithLifecycle()
    val live by g.uploads.live.collectAsStateWithLifecycle()
    val checking by g.uploads.checking.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    var target by rememberSaveable { mutableStateOf(computer ?: computers.firstOrNull()?.caSha256) }
    // Files picked for a computer that is away: held until the person says what to do.
    var held by remember { mutableStateOf<List<Uri>>(emptyList()) }
    var moving by remember { mutableStateOf<UploadEntity?>(null) }
    val targetState = target?.let { states[it] }
    fun send(uris: List<Uri>) {
        val t = target ?: return
        if (uris.isEmpty()) return
        if (targetState != null && awayNow(targetState)) held = uris
        else scope.launch { g.uploads.send(t, uris, fromShare = false) }
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { send(it) }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(100)) { send(it) }
    // A folder goes as a folder (its files in their folders on the computer, "3 of 12" there and here).
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        if (tree != null) {
            runCatching { context.contentResolver.takePersistableUriPermission(tree, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            send(listOf(tree))
        }
    }
    val names = computers.associate { it.caSha256 to it.name }

    LargeTitleScreen(title = stringResource(R.string.send_title), subtitle = stringResource(R.string.send_subtitle), navigation = { BackButton(onBack) }) {
        if (computers.isEmpty()) {
            item(key = "empty") {
                EmptyState(
                    stringResource(R.string.computers_empty_title), stringResource(R.string.send_needs_computer), scene = Scene.SEND,
                    action = { PillButton(stringResource(R.string.action_pair), onClick = openPair) },
                )
            }
            return@LargeTitleScreen
        }
        item(key = "to") { SectionHeader(stringResource(R.string.send_to)) }
        item(key = "targets") {
            TargetList(
                computers = computers.mapNotNull { states[it.caSha256] },
                selected = target ?: "",
                onSelect = { target = it },
                showPhone = false,
            )
        }
        item(key = "pick") {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton(stringResource(R.string.send_photos), Modifier.fillMaxWidth().testTag("send-photos"), enabled = target != null, icon = Icons.Rounded.PhotoLibrary) {
                    media.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SoftButton(stringResource(R.string.send_files), Modifier.weight(1f), enabled = target != null, icon = Icons.AutoMirrored.Rounded.InsertDriveFile) {
                        files.launch(arrayOf("*/*"))
                    }
                    SoftButton(stringResource(R.string.send_folder), Modifier.weight(1f), enabled = target != null, icon = Icons.Rounded.Folder) {
                        folder.launch(null)
                    }
                }
            }
        }
        if (uploads.isNotEmpty()) {
            item(key = "list-h") { SectionHeader(stringResource(R.string.send_list)) }
            outbox(uploads, live, checking, names, fmt, onToggle = { u ->
                if (u.state == DownloadState.PAUSED || u.state == DownloadState.ERROR) g.uploads.resume(u.id) else g.uploads.pause(u.id)
            }, onCancel = { g.uploads.cancel(it.id) }, onMove = if (computers.size > 1) ({ moving = it }) else null)
        }
    }

    if (held.isNotEmpty() && targetState != null) {
        AwayQuestion(targetState, held.size, onSend = {
            val uris = held
            held = emptyList()
            target?.let { t -> scope.launch { g.uploads.send(t, uris, fromShare = false) } }
        }, onCancel = { held = emptyList() })
    }

    moving?.let { u ->
        OneDialog(
            onDismiss = { moving = null },
            title = stringResource(R.string.action_change_computer),
            buttons = listOf(DialogButton(stringResource(R.string.action_cancel)) { moving = null }),
        ) {
            TargetList(
                computers = computers.mapNotNull { states[it.caSha256] },
                selected = u.computerId,
                onSelect = {
                    g.uploads.retarget(u.id, it)
                    moving = null
                },
                showPhone = false,
            )
        }
    }
}

/**
 * Before sending to a computer that is away: says so (since when), and asks: send when it's back
 * (the files wait on the phone and go by themselves), or cancel.
 */
@Composable
fun AwayQuestion(s: ComputerState, count: Int, onSend: () -> Unit, onCancel: () -> Unit, inDialog: Boolean = true) {
    val name = s.computer.name
    val title = stringResource(R.string.send_away_title, name)
    val text = if (reachOf(s) == Reach.NEVER) stringResource(R.string.send_away_text_never, name)
    else stringResource(R.string.send_away_text, lastSeenText(s.computer.lastSeen), name)
    val buttons = listOf(
        DialogButton(stringResource(R.string.action_cancel), onClick = onCancel),
        DialogButton(stringResource(R.string.action_send_when_back), onClick = onSend),
    )
    val files: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit = {
        Spacer(Modifier.height(10.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.CloudOff, contentDescription = null, tint = Ddm.colors.textSecondary, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(pluralStringResource(R.plurals.share_files_count, count, count), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary)
        }
    }
    if (inDialog) OneDialog(onDismiss = onCancel, title = title, text = text, buttons = buttons, content = files)
    else ke.co.kavangi.dannex.ui.oneui.DialogCard(title, text, buttons, files)
}

/**
 * The outbox in groups, in its own order: files sent together (a batch: several at once, a
 * folder) each a group of their own, the files between them sent alone another.
 */
fun outboxGroups(uploads: List<UploadEntity>): List<List<UploadEntity>> {
    val out = mutableListOf<MutableList<UploadEntity>>()
    for (u in uploads) {
        val last = out.lastOrNull()
        if (last != null && last.first().batch == u.batch) last += u else out += mutableListOf(u)
    }
    return out
}

/** Files sent together: how many are on the computer of how many, and what they are (the folder's name, or "12 files"). */
data class BatchCount(val done: Int, val total: Int, val folder: String?)

/** [group]'s count: those no longer listed were sent and cleared (a cancelled one leaves the batch). */
fun batchCount(group: List<UploadEntity>): BatchCount {
    val total = maxOf(group.maxOf { it.batchFiles }, group.size)
    val going = group.count { it.state != DownloadState.DONE }
    return BatchCount(total - going, total, group.firstNotNullOfOrNull { it.folder }?.substringBefore('/'))
}

/** The outbox's rows, as list items: files sent together under their "3 of 12 sent to …". */
fun androidx.compose.foundation.lazy.LazyListScope.outbox(
    uploads: List<UploadEntity>,
    live: Map<Long, Live>,
    checking: Map<Long, Float>,
    names: Map<String, String>,
    fmt: Formats,
    onToggle: (UploadEntity) -> Unit,
    onCancel: (UploadEntity) -> Unit,
    onMove: ((UploadEntity) -> Unit)?,
) {
    for (group in outboxGroups(uploads)) {
        val batch = group.first().batch
        if (batch != null) {
            item(key = "b$batch") {
                BatchHeader(batchCount(group), names[group.first().computerId].orEmpty(), Modifier.animateItem())
            }
        }
        itemsIndexed(group, key = { _, u -> "u${u.id}" }) { i, u ->
            CardSegment(i, group.size, Modifier.animateItem()) {
                OutboxRow(u, live[u.id], names[u.computerId].orEmpty(), fmt, { onToggle(u) }, { onCancel(u) }, onMove?.let { m -> { m(u) } }, checking[u.id])
            }
        }
    }
}

/** Above files sent together: what they are (a folder's name, or "12 files") and "3 of 12 files sent to Studio PC". */
@Composable
fun BatchHeader(count: BatchCount, to: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(start = 28.dp, end = 20.dp, top = 14.dp, bottom = 2.dp)) {
        Text(
            count.folder ?: pluralStringResource(R.plurals.share_files_count, count.total, count.total),
            style = MaterialTheme.typography.titleSmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            pluralStringResource(R.plurals.send_batch_done, count.total, count.done, count.total, to),
            style = Ddm.figures,
            color = if (count.done == count.total) Ddm.colors.good else Ddm.colors.textSecondary,
        )
    }
}

/** The folder of a path the computer answered (`C:\Users\me\Downloads\a.jpg` → `C:\Users\me\Downloads`). */
fun folderOf(path: String): String {
    val cut = maxOf(path.lastIndexOf('\\'), path.lastIndexOf('/'))
    val last = path.substring(cut + 1)
    // A path ending in a file name (it has an extension): its folder; else the folder itself.
    return if (cut > 0 && last.contains('.')) path.substring(0, cut) else path
}

/** Where a send is on its way: the stop it is at (0 waiting … 4 every stop passed) and whether it failed there. */
data class Stage(val at: Int, val failed: Boolean)

fun stageOf(u: UploadEntity, live: Live?): Stage {
    val sent = live?.done ?: u.sent
    val some = sent > 0
    return when (u.state) {
        DownloadState.DONE -> Stage(4, false)
        DownloadState.ERROR -> Stage(if (some) 1 else 0, true)
        DownloadState.PAUSED -> Stage(if (some) 1 else 0, false)
        DownloadState.RUNNING -> when {
            u.size > 0 && sent >= u.size -> Stage(2, false)
            live == null && !some -> Stage(0, false)
            else -> Stage(1, false)
        }
        else -> Stage(0, false)
    }
}

/**
 * One file going to a computer: its kind and name, the words for where it is (Waiting for
 * Studio PC, 42 % · 1.2 MB/s, Delivered, Saved on Studio PC in Downloads, or why it failed), its
 * comet while it goes, its stops (Waiting, Sending, Delivered, Saved), and its actions.
 */
@Composable
fun OutboxRow(
    u: UploadEntity,
    live: Live?,
    to: String,
    fmt: Formats,
    onToggle: () -> Unit,
    onCancel: () -> Unit,
    onMove: (() -> Unit)? = null,
    /** How far its checksum is read before it goes (0 to 1), while it is. */
    checking: Float? = null,
) {
    val c = Ddm.colors
    val sent = live?.done ?: u.sent
    val stage = stageOf(u, live)
    val going = u.state == DownloadState.QUEUED || u.state == DownloadState.RUNNING
    val line = when {
        u.state == DownloadState.DONE -> u.savedIn?.let { stringResource(R.string.saved_on_in, to, folderOf(it)) } ?: stringResource(R.string.sent_computer, to)
        u.state == DownloadState.ERROR -> when {
            u.error?.startsWith("NO_SPACE:") == true -> u.error.split(':').let { p ->
                stringResource(R.string.upload_no_space, to, fmt.size(p.getOrNull(1)?.toLongOrNull() ?: 0), fmt.size(p.getOrNull(2)?.toLongOrNull() ?: 0))
            }
            u.error == Failure.SAID_NO.name -> stringResource(R.string.send_said_no, to)
            u.error == Failure.DAMAGED.name -> stringResource(R.string.send_damaged, to)
            else -> u.error?.let { e -> runCatching { Failure.valueOf(e) }.getOrNull() }?.let { failureText(it) } ?: stringResource(R.string.fail_could_not)
        }
        u.state == DownloadState.PAUSED -> stringResource(R.string.status_paused)
        going && u.error == SendFlow.WAITING_FOR_OK -> stringResource(R.string.send_waiting_ok, to)
        going && u.error == SendFlow.SAID_YES -> stringResource(R.string.send_said_yes, to)
        checking != null -> stringResource(R.string.send_checking, fmt.percent((checking * 1000).toLong(), 1000))
        stage.at == 0 -> stringResource(R.string.send_stage_waiting, to)
        stage.at == 2 -> stringResource(R.string.send_stage_delivered, to)
        else -> listOfNotNull(
            if (u.damaged > 0) stringResource(R.string.send_again_damaged) else null,
            if (u.size > 0) fmt.percent(sent, u.size) else null,
            if (u.size > 0) stringResource(R.string.done_of, fmt.size(sent), fmt.size(u.size)) else fmt.size(sent),
            live?.let { fmt.speed(it.speed) },
        ).joinToString(" · ")
    }
    val shownAs = remember(u.id) { u.state }
    val landed = shownAs != DownloadState.DONE && u.state == DownloadState.DONE
    var menu by remember { mutableStateOf(false) }
    // Its height kept as it goes (its bar and buttons gone once saved, a line that wraps).
    Row(
        Modifier.fillMaxWidth().neverShrink(u.id).padding(start = 18.dp, end = 4.dp, top = 14.dp, bottom = 14.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.spark(landed, c.plum)) { KindIcon(u.name) }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(u.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(
                line,
                style = Ddm.figures,
                color = when {
                    u.state == DownloadState.ERROR -> c.bad
                    u.state == DownloadState.DONE -> c.good
                    else -> c.textSecondary
                },
                maxLines = 3,
            )
            if (checking != null && going) {
                // The file read before it goes: how far, on its bar (then the bar shows the send).
                CometProgress(checking, Flow.RUNNING, height = 5.dp)
            } else if (stage.at == 1 && u.state == DownloadState.RUNNING) {
                CometProgress(if (u.size > 0) sent.toFloat() / u.size else null, Flow.RUNNING, height = 5.dp, pace = paceOf(live?.speed ?: 0))
            }
            StageTrack(
                listOf(
                    stringResource(R.string.stage_waiting),
                    stringResource(R.string.stage_sending),
                    stringResource(R.string.stage_delivered),
                    stringResource(R.string.stage_saved),
                ),
                at = stage.at,
                failed = stage.failed,
                modifier = Modifier.padding(top = 2.dp),
            )
        }
        if (u.state != DownloadState.DONE) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                when (u.state) {
                    DownloadState.ERROR -> RowButton(Icons.Rounded.Refresh, stringResource(R.string.action_retry), tint = c.bad, onClick = onToggle)
                    DownloadState.PAUSED -> RowButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume), strong = true, onClick = onToggle)
                    else -> RowButton(Icons.Rounded.Pause, stringResource(R.string.action_pause), onClick = onToggle)
                }
                Box {
                    ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more), tint = c.textSecondary) { menu = true }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        if (onMove != null) {
                            DropdownMenuItem(text = { Text(stringResource(R.string.action_change_computer)) }, onClick = {
                                menu = false
                                onMove()
                            })
                        }
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_cancel), color = c.bad) }, onClick = {
                            menu = false
                            onCancel()
                        })
                    }
                }
            }
        }
    }
}
