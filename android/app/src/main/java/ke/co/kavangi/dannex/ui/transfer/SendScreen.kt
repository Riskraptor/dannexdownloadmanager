package ke.co.kavangi.dannex.ui.transfer

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.PlayArrow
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.phone.RowButton
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.share.TargetList
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch

/** Send files from this phone to a computer: files, photos and videos, a whole folder. */
@Composable
fun SendScreen(computer: String?, onBack: () -> Unit, openPair: () -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val uploads by g.uploads.items.collectAsStateWithLifecycle()
    val live by g.uploads.live.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    var target by rememberSaveable { mutableStateOf(computer ?: computers.firstOrNull()?.caSha256) }
    fun send(uris: List<Uri>) {
        val t = target ?: return
        if (uris.isNotEmpty()) scope.launch { g.uploads.send(t, uris, fromShare = false) }
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { send(it) }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(100)) { send(it) }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        if (tree != null) {
            runCatching { context.contentResolver.takePersistableUriPermission(tree, android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            val all = mutableListOf<Uri>()
            fun walk(d: DocumentFile?) {
                d?.listFiles()?.forEach { f -> if (f.isDirectory) walk(f) else all += f.uri }
            }
            walk(DocumentFile.fromTreeUri(context, tree))
            send(all)
        }
    }

    LargeTitleScreen(title = stringResource(R.string.send_title), subtitle = stringResource(R.string.send_subtitle), navigation = { BackButton(onBack) }) {
        if (computers.isEmpty()) {
            item(key = "empty") { EmptyState(stringResource(R.string.computers_empty_title), stringResource(R.string.send_needs_computer),
                action = { PillButton(stringResource(R.string.action_pair), onClick = openPair) }) }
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
                PillButton(stringResource(R.string.send_photos), Modifier.fillMaxWidth(), enabled = target != null, icon = Icons.Rounded.PhotoLibrary) {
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
            itemsIndexed(uploads, key = { _, u -> u.id }) { i, u ->
                CardSegment(i, uploads.size, Modifier.animateItem()) {
                    UploadRow(u, live[u.id], computers.firstOrNull { it.caSha256 == u.computerId }?.name.orEmpty(), fmt,
                        onToggle = { if (u.state == DownloadState.PAUSED || u.state == DownloadState.ERROR) g.uploads.resume(u.id) else g.uploads.pause(u.id) },
                        onCancel = { g.uploads.cancel(u.id) })
                }
            }
        }
    }
}

/** The folder of a path the computer answered (`C:\Users\me\Downloads\a.jpg` → `C:\Users\me\Downloads`). */
fun folderOf(path: String): String {
    val cut = maxOf(path.lastIndexOf('\\'), path.lastIndexOf('/'))
    val last = path.substring(cut + 1)
    // A path ending in a file name (it has an extension): its folder; else the folder itself.
    return if (cut > 0 && last.contains('.')) path.substring(0, cut) else path
}

@Composable
fun UploadRow(u: UploadEntity, live: Live?, to: String, fmt: ke.co.kavangi.dannex.core.Formats, onToggle: () -> Unit, onCancel: () -> Unit) {
    val c = Ddm.colors
    val sent = live?.done ?: u.sent
    val line = when (u.state) {
        DownloadState.DONE -> u.savedIn?.let { stringResource(R.string.saved_on_in, to, folderOf(it)) } ?: stringResource(R.string.sent_computer, to)
        DownloadState.ERROR -> when {
            u.error?.startsWith("NO_SPACE:") == true -> u.error.split(':').let { p ->
                stringResource(R.string.upload_no_space, to, fmt.size(p.getOrNull(1)?.toLongOrNull() ?: 0), fmt.size(p.getOrNull(2)?.toLongOrNull() ?: 0))
            }
            else -> u.error?.let { e -> runCatching { Failure.valueOf(e) }.getOrNull() }?.let { failureText(it) } ?: stringResource(R.string.fail_could_not)
        }
        DownloadState.PAUSED -> stringResource(R.string.status_paused)
        // Still only reaching the computer (nothing sent yet): the same words as waiting, so the
        // row doesn't flicker between them and "0%" while it can't be reached.
        DownloadState.RUNNING if live == null && sent == 0L -> stringResource(R.string.send_waiting, to)
        DownloadState.RUNNING -> listOfNotNull(
            if (u.size > 0) fmt.percent(sent, u.size) else null,
            if (u.size > 0) stringResource(R.string.done_of, fmt.size(sent), fmt.size(u.size)) else fmt.size(sent),
            live?.let { fmt.speed(it.speed) },
        ).joinToString(" · ")
        else -> stringResource(R.string.send_waiting, to)
    }
    // Its height kept as it goes (its bar and buttons gone once sent, a line that wraps).
    Row(
        Modifier.fillMaxWidth().neverShrink(u.id).padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        KindIcon(u.name)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(u.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (u.state != DownloadState.DONE) Progress(if (u.size > 0) sent.toFloat() / u.size else null, Modifier.padding(vertical = 4.dp))
            Text(line, style = MaterialTheme.typography.bodySmall, color = if (u.state == DownloadState.ERROR) c.bad else c.textSecondary)
        }
        if (u.state != DownloadState.DONE) {
            RowButton(
                if (u.state == DownloadState.PAUSED || u.state == DownloadState.ERROR) Icons.Rounded.PlayArrow else Icons.Rounded.Pause,
                stringResource(if (u.state == DownloadState.PAUSED || u.state == DownloadState.ERROR) R.string.action_resume else R.string.action_pause),
                onClick = onToggle,
            )
            RowButton(Icons.Rounded.Close, stringResource(R.string.action_cancel), onClick = onCancel)
        }
    }
}
