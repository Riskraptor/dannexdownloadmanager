package ke.co.kavangi.dannex.ui.phone

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.InstallMobile
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.text.DateFormat
import java.util.Date

/** A download's details and everything that can be done with it. */
@Composable
fun DownloadSheet(
    e: Entry.Download,
    fmt: Formats,
    vm: PhoneViewModel,
    from: String?,
    onDismiss: () -> Unit,
    onRemove: () -> Unit,
    context: Context,
) {
    Sheet(onDismiss) { DownloadDetails(e, fmt, vm, from, onDismiss, onRemove, context) }
}

/** Where a download comes from, as a person knows it: a video's page, not where its streams were for an hour. */
private fun addressOf(d: ke.co.kavangi.dannex.data.DownloadEntity): String =
    if (d.media != null) d.page ?: ke.co.kavangi.dannex.video.VideoDesk.plain(d.url) else d.finalUrl ?: d.url

/** The details themselves: in a sheet on phones, in the pane beside the list on wide screens. */
@Composable
fun ColumnScope.DownloadDetails(
    e: Entry.Download,
    fmt: Formats,
    vm: PhoneViewModel,
    from: String?,
    onDismiss: () -> Unit,
    onRemove: () -> Unit,
    context: Context,
) {
    val d = e.d
    val (line, tint) = downloadLine(e, fmt, vm::problemText)
    var look by remember(d.id) { mutableStateOf<ke.co.kavangi.dannex.video.PageRef?>(null) }
    look?.let { ke.co.kavangi.dannex.ui.video.VideoSheet(it) { look = null } }
    run {
        Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
            KindIcon(d.fileName)
            Spacer(Modifier.width(14.dp))
            Text(d.fileName, style = MaterialTheme.typography.titleMedium, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        Spacer(Modifier.height(8.dp))
        // Its room kept as the speed and time left change: the sheet's top doesn't bob.
        if (d.state != DownloadState.DONE) {
            val size = if (d.size > 0) d.size else e.live?.size ?: -1
            val done = e.live?.done ?: d.done
            ke.co.kavangi.dannex.ui.oneui.CometProgress(
                progress = if (size > 0) done.toFloat() / size else if (d.state == DownloadState.RUNNING) null else 0f,
                flow = flowOf(d.state),
                height = 8.dp,
                pace = paceOf(e.live?.speed ?: 0),
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 6.dp),
            )
        }
        Text(
            line, style = Ddm.figures.copy(fontSize = MaterialTheme.typography.bodyMedium.fontSize), color = tint ?: Ddm.colors.textSecondary,
            modifier = Modifier.neverShrink(d.id).padding(horizontal = 24.dp),
        )
        Spacer(Modifier.height(12.dp))
        if (from != null) InfoLine(stringResource(R.string.info_sent_by), from)
        if (d.state == DownloadState.DONE) SavedInMove(d, vm, context) else InfoLine(stringResource(R.string.info_saved_in), savedIn(d.dir, d.treeUri))
        if (from == null) InfoLine(stringResource(R.string.info_address), addressOf(d))
        InfoLine(stringResource(R.string.info_added), DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(d.addedAt)))
        Spacer(Modifier.height(16.dp))
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            when (d.state) {
                DownloadState.DONE -> {
                    val apk = MediaKinds.isApk(d.fileName)
                    // A .torrent file: added to the phone's torrents, not opened elsewhere.
                    val torrentFile = MediaKinds.kind(d.fileName) == MediaKinds.Kind.TORRENT
                    PillButton(
                        stringResource(
                            when {
                                apk -> R.string.action_install
                                torrentFile -> R.string.action_add_torrent
                                MediaKinds.isPlayable(d.fileName) -> R.string.action_play
                                else -> R.string.action_open
                            },
                        ),
                        Modifier.weight(1f),
                        icon = when {
                            apk -> Icons.Rounded.InstallMobile
                            MediaKinds.isPlayable(d.fileName) -> Icons.Rounded.PlayArrow
                            else -> Icons.AutoMirrored.Rounded.OpenInNew
                        },
                    ) {
                        when {
                            apk -> install(context, d.contentUri)
                            torrentFile -> vm.addTorrent(context, d)
                            else -> vm.open(context, d)
                        }
                        onDismiss()
                    }
                    SoftButton(stringResource(R.string.action_share), Modifier.weight(1f), icon = Icons.Rounded.Share) { vm.share(context, d) }
                }
                DownloadState.PAUSED -> PillButton(stringResource(R.string.action_resume), Modifier.weight(1f), icon = Icons.Rounded.PlayArrow) {
                    vm.resume(e)
                }
                DownloadState.ERROR -> {
                    PillButton(stringResource(R.string.action_retry), Modifier.weight(1f), icon = Icons.Rounded.Refresh) {
                        vm.resume(e)
                    }
                    // Its address is a page: the videos on it, when the phone can look.
                    if (d.error == ke.co.kavangi.dannex.downloads.Problem.WEB_PAGE.code && vm.looksAt(d.url)) {
                        SoftButton(stringResource(R.string.video_look_page), Modifier.weight(1f)) { look = ke.co.kavangi.dannex.video.PageRef(d.url, referer = d.referer, userAgent = d.userAgent) }
                    }
                    // The phone is full: Android's storage page, then Try again.
                    if (d.error == ke.co.kavangi.dannex.downloads.Problem.DISK_FULL.code) {
                        SoftButton(stringResource(R.string.action_free_space), Modifier.weight(1f)) {
                            ke.co.kavangi.dannex.core.SystemPages.storage(context)
                        }
                    }
                }
                // A recording can't go on later from where it was: stopped, what came is kept as its file.
                else -> if (e.live?.step == ke.co.kavangi.dannex.downloads.Live.Step.RECORDING) {
                    PillButton(stringResource(R.string.action_stop_recording), Modifier.weight(1f), icon = Icons.Rounded.Stop) { vm.pause(e) }
                } else {
                    PillButton(stringResource(R.string.action_pause), Modifier.weight(1f), icon = Icons.Rounded.Pause) { vm.pause(e) }
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (from == null) {
                SoftButton(stringResource(R.string.action_copy_link), Modifier.weight(1f), icon = Icons.Rounded.ContentCopy) {
                    vm.copyLink(context, if (d.media != null) addressOf(d) else d.url)
                }
            }
            SoftButton(stringResource(R.string.action_delete), Modifier.weight(1f), icon = Icons.Rounded.DeleteOutline, onClick = onRemove)
        }
    }
}

/**
 * Where a finished file is, and Move: Android's folder picker, then the file copied there whole
 * before the old one goes. The line says why when it stays.
 */
@Composable
private fun SavedInMove(d: ke.co.kavangi.dannex.data.DownloadEntity, vm: PhoneViewModel, context: Context) {
    var moving by remember(d.id) { mutableStateOf(false) }
    var notMoved by remember(d.id) { mutableStateOf<Storage.NotMoved?>(null) }
    val haptics = LocalHapticFeedback.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        moving = true
        notMoved = null
        vm.move(d, uri.toString()) { why ->
            moving = false
            notMoved = why
            haptics.performHapticFeedback(if (why == null) HapticFeedbackType.Confirm else HapticFeedbackType.Reject)
        }
    }
    InfoLine(
        stringResource(R.string.info_saved_in),
        savedIn(d.dir, d.treeUri),
        action = stringResource(if (moving) R.string.moving else R.string.action_move),
        note = notMoved?.let {
            stringResource(
                when (it) {
                    Storage.NotMoved.NO_ROOM -> R.string.move_no_room
                    Storage.NotMoved.TOO_BIG -> R.string.move_too_big
                    Storage.NotMoved.UNREACHABLE -> R.string.move_unreachable
                    Storage.NotMoved.FAILED -> R.string.move_failed
                },
            )
        },
        onAction = if (moving) null else ({ pick.launch(null) }),
    )
}

@Composable
private fun savedIn(dir: String, tree: String?): String {
    if (tree != null) return Uri.parse(tree).lastPathSegment?.substringAfter(':') ?: tree
    val root = android.os.Environment.getExternalStorageDirectory().path
    return if (dir.startsWith(root)) dir.removePrefix(root).trimStart('/') else dir
}

/** Android's own installer for an app a computer sent (the person confirms there). */
fun install(context: Context, uri: String?) {
    val u = uri?.let(Uri::parse) ?: return
    val i = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(u, MediaKinds.mimeOf("x.apk"))
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    if (!ke.co.kavangi.dannex.core.SystemPages.canInstallApps(context)) {
        // Android asks for "Install unknown apps" first: say why, and open that page.
        android.widget.Toast.makeText(context, R.string.install_needs_permission, android.widget.Toast.LENGTH_LONG).show()
        ke.co.kavangi.dannex.core.SystemPages.installApps(context)
        return
    }
    runCatching { context.startActivity(i) }
}
