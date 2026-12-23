package ke.co.kavangi.dannex.ui.phone

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.DriveFileMove
import androidx.compose.material.icons.rounded.AddLink
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DriveFileRenameOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Verified
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.Receiving
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.VideoDesk

/** What a download's sheet and page do, given by the screen that shows them. */
class DownloadActs(
    /** Open, play or install the finished file. */
    val open: (DownloadEntity) -> Unit,
    /** Pause what runs or waits; go on with (try again, save) what doesn't. */
    val toggle: (Entry.Download) -> Unit,
    /** Download it now, out of its queue, whatever that waits for. */
    val now: (DownloadEntity) -> Unit,
    val share: (DownloadEntity) -> Unit,
    val copyLink: (DownloadEntity) -> Unit,
    val again: (DownloadEntity) -> Unit,
    val rename: (DownloadEntity) -> Unit,
    val move: (DownloadEntity) -> Unit,
    val queue: (DownloadEntity) -> Unit,
    val address: (DownloadEntity) -> Unit,
    /** Look for the videos on the page its address is, where the phone can. */
    val look: (DownloadEntity) -> Unit,
    val looks: (DownloadEntity) -> Boolean,
    val checksum: (DownloadEntity) -> Unit,
    val remove: (Entry.Download) -> Unit,
)

/** [vm]'s and [asks]'s acts on a download, as the screens give them to the sheet and the page. */
fun actsOf(context: Context, vm: PhoneViewModel, asks: DownloadAsks) = DownloadActs(
    open = { vm.open(context, it) },
    toggle = vm::toggleRun,
    now = vm::now,
    share = { vm.share(context, listOf(it)) },
    copyLink = { vm.copyLink(context, addressOf(it)) },
    again = { vm.again(it) },
    rename = asks::rename,
    move = asks::move,
    queue = { asks.queue(listOf(it)) },
    address = asks::address,
    look = asks::look,
    looks = { it.error == Problem.WEB_PAGE.code && vm.looksAt(it.url) },
    checksum = asks::checksum,
    remove = { asks.remove(listOf(it)) },
)

/** Whether what holds [d] is its queue's hours: only then it can be let go alone. */
internal fun heldByQueue(d: DownloadEntity): Boolean = d.state == DownloadState.WAITING &&
    Hold.of(d.error).let { it == Hold.SCHEDULE || it == Hold.STOPPED }

/** Everything that can be done with download [e], from below. [onDetails]: its page (null where that is open already). */
@Composable
fun DownloadSheet(e: Entry.Download, fmt: Formats, line: Pair<String, Color?>, acts: DownloadActs, onDismiss: () -> Unit, onDetails: (() -> Unit)?) {
    Sheet(onDismiss) { DownloadMenu(e, fmt, line, acts, onDismiss, onDetails) }
}

/** Where a download comes from, as a person knows it: a video's page, not where its streams were for an hour. */
internal fun addressOf(d: DownloadEntity): String = if (d.media != null) d.page ?: VideoDesk.plain(d.url) else d.url

/** The sheet's content: the file, its main action, then every other one by name. */
@Composable
fun ColumnScope.DownloadMenu(e: Entry.Download, fmt: Formats, line: Pair<String, Color?>, acts: DownloadActs, onDismiss: () -> Unit, onDetails: (() -> Unit)?) {
    val d = e.d
    val context = LocalContext.current
    val done = d.state == DownloadState.DONE
    val own = d.computerId == null
    fun then(f: (DownloadEntity) -> Unit): () -> Unit = {
        onDismiss()
        f(d)
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
        FileTile(d, size = 56.dp)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f).neverShrink(d.id), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(d.fileName, style = MaterialTheme.typography.titleMedium, maxLines = 3, overflow = TextOverflow.Ellipsis)
            Text(line.first, style = Ddm.figures, color = line.second ?: Ddm.colors.textSecondary)
        }
    }
    Spacer(Modifier.height(18.dp))
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        val (label, icon) = mainAction(d, e.recording)
        PillButton(stringResource(label), Modifier.weight(1f).testTag("download-main"), icon = icon) {
            when {
                done -> then(acts.open)()
                heldByQueue(d) -> then(acts.now)()
                else -> acts.toggle(e)
            }
        }
        when {
            done -> SoftButton(stringResource(R.string.action_share), Modifier.weight(1f), icon = Icons.Rounded.Share, onClick = then(acts.share))
            // The phone is full: Android's storage page, then Try again.
            d.error == Problem.DISK_FULL.code -> SoftButton(stringResource(R.string.action_free_space), Modifier.weight(1f), icon = Icons.Rounded.CleaningServices) { SystemPages.storage(context) }
            // Its address is a page: the videos on it.
            acts.looks(d) -> SoftButton(stringResource(R.string.video_look_page), Modifier.weight(1f), onClick = then(acts.look))
            own && d.media == null && (d.error == Problem.GONE.code || d.error == Problem.DENIED.code) ->
                SoftButton(stringResource(R.string.action_renew), Modifier.weight(1f), icon = Icons.Rounded.AddLink, onClick = then(acts.address))
        }
    }
    Spacer(Modifier.height(10.dp))
    if (onDetails != null) {
        SheetRow(Icons.Rounded.Info, stringResource(R.string.action_details)) {
            onDismiss()
            onDetails()
        }
    }
    SheetRow(Icons.Rounded.DriveFileRenameOutline, stringResource(R.string.action_rename), onClick = then(acts.rename))
    SheetRow(Icons.AutoMirrored.Rounded.DriveFileMove, stringResource(R.string.action_move_to), onClick = then(acts.move))
    if (!done && own) SheetRow(Icons.Rounded.Schedule, stringResource(R.string.queue_choose), onClick = then(acts.queue))
    if (own) {
        SheetRow(Icons.Rounded.ContentCopy, stringResource(R.string.action_copy_link), onClick = then(acts.copyLink))
        if (done) SheetRow(Icons.Rounded.Download, stringResource(R.string.action_again), onClick = then(acts.again))
        else if (d.media == null) SheetRow(Icons.Rounded.AddLink, stringResource(R.string.action_renew), onClick = then(acts.address))
    }
    if (done) SheetRow(Icons.Rounded.Verified, stringResource(R.string.action_checksum), onClick = then(acts.checksum))
    Divider(Modifier.padding(vertical = 4.dp))
    SheetRow(Icons.Rounded.DeleteOutline, stringResource(R.string.action_remove), tint = Ddm.colors.bad) {
        onDismiss()
        acts.remove(e)
    }
}

/** The one thing to do with [d] as it stands; [recording]: a live broadcast is, which can't go on later from where it was. */
internal fun mainAction(d: DownloadEntity, recording: Boolean = false): Pair<Int, ImageVector> = when (d.state) {
    DownloadState.DONE -> doneAction(d.fileName)
    DownloadState.PAUSED -> if (d.error == Receiving.CONFIRM) R.string.action_save to Icons.Rounded.Download else R.string.action_resume to Icons.Rounded.PlayArrow
    DownloadState.ERROR -> R.string.action_retry to Icons.Rounded.Refresh
    else -> if (recording) R.string.action_stop_recording to Icons.Rounded.Stop else if (heldByQueue(d)) R.string.action_download_now to Icons.Rounded.PlayArrow else R.string.action_pause to Icons.Rounded.Pause
}

/** A row of a sheet: what it does, by name. */
@Composable
internal fun SheetRow(icon: ImageVector, label: String, tint: Color = Ddm.colors.text, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).heightIn(min = 50.dp).padding(horizontal = 26.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = if (tint == Ddm.colors.text) Ddm.colors.textSecondary else tint, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(20.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = tint)
    }
}

/** The folder a download is in, as the person would look for it. */
fun savedIn(d: DownloadEntity): String {
    val tree = d.treeUri
    if (tree != null) return Uri.parse(tree).lastPathSegment?.substringAfter(':')?.ifEmpty { null } ?: tree
    val dir = if (d.state == DownloadState.DONE) d.dir else d.destDir ?: d.dir
    val root = Environment.getExternalStorageDirectory().path
    return if (dir.startsWith(root)) dir.removePrefix(root).trimStart('/') else dir
}

/** Android's own installer for an app a computer sent (the person confirms there). */
fun install(context: Context, uri: String?) {
    val u = uri?.let(Uri::parse) ?: return
    val i = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(u, MediaKinds.mimeOf("x.apk"))
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    if (!SystemPages.canInstallApps(context)) {
        // Android asks for "Install unknown apps" first: say why, and open that page.
        android.widget.Toast.makeText(context, R.string.install_needs_permission, android.widget.Toast.LENGTH_LONG).show()
        SystemPages.installApps(context)
        return
    }
    runCatching { context.startActivity(i) }
}
