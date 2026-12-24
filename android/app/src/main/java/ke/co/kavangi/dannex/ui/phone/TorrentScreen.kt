package ke.co.kavangi.dannex.ui.phone

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A torrent: its progress and peers, its files (each chosen or not), any video played as it comes. */
@Composable
fun TorrentScreen(hash: String, autoplay: Boolean = false, onBack: () -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val fmt = rememberFormats()
    val all by g.torrents.torrents.collectAsStateWithLifecycle()
    val listed by g.torrents.listed.collectAsStateWithLifecycle()
    val t = all.firstOrNull { it.hash == hash }
    // The torrents not listed yet (the app just started, from a notification): its page's shapes if that lasts.
    val slowList = ke.co.kavangi.dannex.ui.oneui.settled(!listed, afterMs = 250)
    // Nobody answers for its file list: said, after a while.
    val unanswered = ke.co.kavangi.dannex.ui.oneui.settled(t?.phase == TorrentPhase.METADATA && t.peers == 0, afterMs = 45_000)
    var removing by remember { mutableStateOf(false) }
    var moveRefused by remember { mutableStateOf(false) }
    // Move: a folder picked; torrents need one on the phone's own storage (libtorrent writes by path).
    val pickFolder = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree(),
    ) { uri ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                )
            }
            val folder = g.storage.folderAt(uri.toString())
            if (folder.treeUri == null) g.torrents.move(hash, folder.dir) else moveRefused = true
        }
    }
    // Watch now: the largest video plays as soon as the file list is here.
    var played by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(!autoplay) }
    androidx.compose.runtime.LaunchedEffect(t?.files?.size, played) {
        val files = t?.files.orEmpty()
        if (!played && files.isNotEmpty()) {
            files.filter { it.playable }.maxByOrNull { it.size }?.let { f ->
                played = true
                PlayerActivity.playTorrent(context, hash, f.index, f.name, files.map { it.name })
            }
        }
    }

    LargeTitleScreen(
        title = t?.name ?: stringResource(R.string.torrent_title),
        subtitle = t?.let { phaseText(it.phase) },
        navigation = { BackButton(onBack) },
    ) {
        if (t == null) {
            if (listed) {
                item(key = "gone") { EmptyState(stringResource(R.string.torrent_gone_title), stringResource(R.string.torrent_gone_text)) }
            } else if (slowList) {
                item(key = "loading") { TorrentLoading(Modifier.animateItem()) }
            }
            return@LargeTitleScreen
        }
        item(key = "progress") {
            // Its speeds and peers change every second: the files below don't bob with them.
            Card(Modifier.neverShrink(hash)) {
                Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Progress(
                        if (t.phase == TorrentPhase.METADATA) null else t.progress,
                        color = if (t.phase == TorrentPhase.SEEDING) Ddm.colors.good else Ddm.colors.accent,
                    )
                    Text(
                        listOfNotNull(
                            if (t.size > 0) stringResource(R.string.done_of, fmt.size(t.done), fmt.size(t.size)) else null,
                            if (t.size > 0) fmt.percent(t.done, t.size) else null,
                            fmt.timeLeft(t.size, t.done, t.downSpeed),
                        ).joinToString(" · "),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        listOf(
                            stringResource(R.string.download_speed, fmt.speed(t.downSpeed)),
                            stringResource(R.string.upload_speed, fmt.speed(t.upSpeed)),
                            pluralStringResource(R.plurals.seeds_count, t.seeds, t.seeds),
                            pluralStringResource(R.plurals.peers_count, t.peers, t.peers),
                        ).joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall,
                    )
                    if (t.phase == TorrentPhase.WAITING_WIFI) {
                        Text(stringResource(R.string.torrent_waiting_wifi), style = MaterialTheme.typography.bodySmall, color = Ddm.colors.warn)
                    }
                    t.error?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Ddm.colors.bad) }
                }
            }
        }
        item(key = "actions") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (t.phase == TorrentPhase.PAUSED || t.phase == TorrentPhase.ERROR || t.phase == TorrentPhase.COMPLETE) {
                    PillButton(
                        stringResource(if (t.phase == TorrentPhase.COMPLETE) R.string.action_seed else R.string.action_resume),
                        Modifier.weight(1f), icon = Icons.Rounded.PlayArrow,
                    ) { g.torrents.resume(hash) }
                } else {
                    PillButton(stringResource(R.string.action_pause), Modifier.weight(1f), icon = Icons.Rounded.Pause) { g.torrents.pause(hash) }
                }
                SoftButton(stringResource(R.string.action_delete), Modifier.weight(1f), icon = Icons.Rounded.DeleteOutline) { removing = true }
            }
        }
        item(key = "folder") {
            // Where its files are, and Move (any time: libtorrent goes on from the new place).
            Card {
                ke.co.kavangi.dannex.ui.oneui.OneRow(
                    title = stringResource(R.string.torrent_saved_in),
                    summary = java.io.File(t.dir).name.ifEmpty { t.dir },
                    summaryAccent = true,
                    enabled = t.phase != TorrentPhase.MOVING,
                    onClick = { pickFolder.launch(null) },
                    trailing = { Text(stringResource(R.string.action_move), color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge) },
                )
            }
        }
        if (t.files.isEmpty()) {
            // Its file list asked of its peers: why it takes a moment, and the list's shape. Not
            // asked while it is paused or waits for Wi-Fi: no shapes then, for nothing is coming.
            item(key = "metadata") {
                Text(
                    stringResource(
                        when {
                            !t.active -> R.string.torrent_files_later
                            unanswered -> R.string.torrent_metadata_slow
                            else -> R.string.torrent_metadata_wait
                        },
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Ddm.colors.textSecondary,
                    modifier = Modifier.animateContentSize().padding(start = 28.dp, end = 28.dp, top = 16.dp, bottom = 4.dp),
                )
            }
            if (t.active) item(key = "metadata-files") {
                ke.co.kavangi.dannex.ui.oneui.Waiting(Modifier.animateItem()) {
                    Card { repeat(3) { i -> ke.co.kavangi.dannex.ui.oneui.SkeletonFile(index = i) } }
                }
            }
        } else {
            item(key = "files-header") { SectionHeader(pluralStringResource(R.plurals.files_count, t.files.size, t.files.size)) }
            itemsIndexed(t.files, key = { _, f -> "f${f.index}" }) { i, f ->
                CardSegment(i, t.files.size) {
                    Row(
                        Modifier.fillMaxWidth().neverShrink(f.index).clickable {
                            g.torrents.setWanted(hash, t.files.map { if (it.index == f.index) !f.wanted else it.wanted })
                        }.padding(start = 8.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(
                            checked = f.wanted,
                            onCheckedChange = { w -> g.torrents.setWanted(hash, t.files.map { if (it.index == f.index) w else it.wanted }) },
                            colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                        )
                        Column(Modifier.weight(1f)) {
                            Text(f.path, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(
                                if (f.size > 0) "${fmt.percent(f.done, f.size)} · ${fmt.size(f.size)}" else fmt.size(f.size),
                                style = MaterialTheme.typography.bodySmall,
                            )
                            // Its bar's room kept while it isn't wanted: ticking a file doesn't move the rows.
                            if (f.done < f.size) {
                                if (f.wanted) Progress(f.done.toFloat() / f.size.coerceAtLeast(1), Modifier.padding(top = 4.dp))
                                else Spacer(Modifier.height(8.dp))
                            }
                        }
                        if (f.playable) {
                            Spacer(Modifier.width(6.dp))
                            RowButton(Icons.Rounded.PlayCircle, stringResource(R.string.action_play_now)) {
                                PlayerActivity.playTorrent(context, hash, f.index, f.name, t.files.map { it.name })
                            }
                        }
                    }
                }
            }
        }
    }

    if (moveRefused) {
        OneDialog(
            onDismiss = { moveRefused = false },
            title = stringResource(R.string.torrent_move_refused_title),
            text = stringResource(R.string.torrent_move_refused_text),
            buttons = listOf(DialogButton(stringResource(R.string.action_ok)) { moveRefused = false }),
        )
    }

    if (removing && t != null) {
        var alsoFiles by remember { mutableStateOf(false) }
        OneDialog(
            onDismiss = { removing = false },
            title = stringResource(R.string.remove_one_title, t.name),
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel)) { removing = false },
                DialogButton(stringResource(if (alsoFiles) R.string.action_delete else R.string.action_remove), destructive = alsoFiles) {
                    g.torrents.remove(hash, alsoFiles)
                    removing = false
                    onBack()
                },
            ),
        ) {
            Row(Modifier.fillMaxWidth().clickable { alsoFiles = !alsoFiles }, verticalAlignment = Alignment.CenterVertically) {
                Checkbox(
                    checked = alsoFiles,
                    onCheckedChange = { alsoFiles = it },
                    colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                )
                Text(stringResource(R.string.delete_files_too), style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

/** A torrent's page while the torrents are listed: its progress card's shape, its buttons', its files'. */
@Composable
internal fun TorrentLoading(modifier: Modifier = Modifier) {
    ke.co.kavangi.dannex.ui.oneui.Waiting(modifier) {
        Card {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                ke.co.kavangi.dannex.ui.oneui.Bone(Modifier.fillMaxWidth().height(5.dp))
                ke.co.kavangi.dannex.ui.oneui.SkeletonLine(0.62f)
                ke.co.kavangi.dannex.ui.oneui.SkeletonLine(0.84f, height = 10.dp)
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            repeat(2) { ke.co.kavangi.dannex.ui.oneui.Bone(Modifier.weight(1f).height(52.dp)) }
        }
        Card { repeat(3) { i -> ke.co.kavangi.dannex.ui.oneui.SkeletonFile(index = i) } }
    }
}
