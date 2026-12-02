package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.Archive
import androidx.compose.material.icons.rounded.AudioFile
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A file's kind as a rounded, tinted square (video, sound, app, archive…). */
@Composable
fun KindIcon(name: String, torrent: Boolean = false, selected: Boolean = false) {
    val c = Ddm.colors
    val (icon, tint) = when {
        selected -> Icons.Rounded.CheckCircle to c.accent
        torrent -> Icons.Rounded.Hub to Color(0xFF7B61FF)
        else -> when (MediaKinds.kind(name)) {
            MediaKinds.Kind.VIDEO -> Icons.Rounded.Movie to Color(0xFFE5484D)
            MediaKinds.Kind.AUDIO -> Icons.Rounded.AudioFile to Color(0xFFF08C2E)
            MediaKinds.Kind.IMAGE -> Icons.Rounded.Image to Color(0xFF2EAD6B)
            MediaKinds.Kind.ARCHIVE -> Icons.Rounded.Archive to Color(0xFFB08A3E)
            MediaKinds.Kind.DOCUMENT -> Icons.Rounded.Description to Color(0xFF3B82F6)
            MediaKinds.Kind.APP -> Icons.Rounded.Android to Color(0xFF3DBA6F)
            MediaKinds.Kind.TORRENT -> Icons.Rounded.Hub to Color(0xFF7B61FF)
            MediaKinds.Kind.OTHER -> Icons.AutoMirrored.Rounded.InsertDriveFile to Color(0xFF7C86A2)
        }
    }
    Box(
        Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)).background(tint.copy(alpha = if (c.dark) 0.22f else 0.14f)),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(24.dp))
    }
}

/** The words for a download's state: what DDM shows on the desktop, said for the phone. */
@Composable
fun downloadLine(e: Entry.Download, fmt: Formats, problem: (String?) -> String): Pair<String, Color?> {
    val c = Ddm.colors
    val d = e.d
    val live = e.live
    val done = live?.done ?: d.done
    val size = if (d.size > 0) d.size else live?.size ?: -1
    return when (d.state) {
        DownloadState.DONE -> fmt.size(d.size.coerceAtLeast(d.done)) to null
        DownloadState.RUNNING -> {
            val parts = mutableListOf<String>()
            if (size > 0) parts += fmt.percent(done, size)
            parts += if (size > 0) stringResource(R.string.done_of, fmt.size(done), fmt.size(size)) else fmt.size(done)
            if (live != null) {
                parts += fmt.speed(live.speed)
                fmt.timeLeft(size, done, live.speed)?.let { parts += it }
            } else {
                parts += stringResource(R.string.status_connecting)
            }
            parts.joinToString(" · ") to null
        }
        DownloadState.QUEUED -> (
            if (d.error != null) stringResource(R.string.status_retrying, problem(d.error)) else stringResource(R.string.status_queued)
            ) to null
        DownloadState.WAITING -> stringResource(R.string.status_waiting_network) to c.warn
        DownloadState.PAUSED -> listOfNotNull(
            stringResource(R.string.status_paused),
            if (size > 0) fmt.percent(done, size) else null,
            if (size > 0) stringResource(R.string.done_of, fmt.size(done), fmt.size(size)) else null,
        ).joinToString(" · ") to null
        DownloadState.ERROR -> problem(d.error) to c.bad
    }
}

@Composable
fun DownloadRow(
    e: Entry.Download,
    fmt: Formats,
    problem: (String?) -> String,
    selected: Boolean,
    from: String?,
    onToggle: () -> Unit,
) {
    val c = Ddm.colors
    val d = e.d
    val (line, tint) = downloadLine(e, fmt, problem)
    val size = if (d.size > 0) d.size else e.live?.size ?: -1
    val done = e.live?.done ?: d.done
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        KindIcon(d.fileName, selected = selected)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Text(d.fileName, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (d.state != DownloadState.DONE) {
                Progress(
                    progress = if (size > 0) done.toFloat() / size else if (d.state == DownloadState.RUNNING) null else 0f,
                    color = if (d.state == DownloadState.ERROR) c.bad else if (d.state == DownloadState.RUNNING) c.accent else c.textSecondary,
                )
            }
            Text(line, style = MaterialTheme.typography.bodySmall, color = tint ?: c.textSecondary, maxLines = 2)
            if (from != null) {
                Text(stringResource(R.string.sent_by, from), style = MaterialTheme.typography.bodySmall, color = c.accent, maxLines = 1)
            }
        }
        when (d.state) {
            DownloadState.RUNNING, DownloadState.QUEUED, DownloadState.WAITING ->
                RowButton(Icons.Rounded.Pause, stringResource(R.string.action_pause), onToggle)
            DownloadState.PAUSED -> RowButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume), onToggle)
            DownloadState.ERROR -> RowButton(Icons.Rounded.Refresh, stringResource(R.string.action_retry), onToggle)
            DownloadState.DONE -> Unit
        }
    }
}

@Composable
fun TorrentRow(e: Entry.Torrent, fmt: Formats, selected: Boolean, onToggle: () -> Unit) {
    val c = Ddm.colors
    val t = e.t
    val phase = phaseText(t.phase)
    val parts = mutableListOf(phase)
    if (t.size > 0 && t.phase != TorrentPhase.COMPLETE) parts += fmt.percent(t.done, t.size)
    if (t.size > 0) parts += if (t.phase == TorrentPhase.COMPLETE || t.phase == TorrentPhase.SEEDING) fmt.size(t.size)
    else stringResource(R.string.done_of, fmt.size(t.done), fmt.size(t.size))
    if (t.phase == TorrentPhase.DOWNLOADING) {
        parts += fmt.speed(t.downSpeed)
        fmt.timeLeft(t.size, t.done, t.downSpeed)?.let { parts += it }
    }
    if (t.phase == TorrentPhase.SEEDING) parts += stringResource(R.string.upload_speed, fmt.speed(t.upSpeed))
    if (t.active) parts += pluralStringResource(R.plurals.peers_count, t.peers, t.peers)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        KindIcon(t.name, torrent = true, selected = selected)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Text(t.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (t.phase != TorrentPhase.COMPLETE) {
                Progress(
                    progress = if (t.phase == TorrentPhase.METADATA || t.phase == TorrentPhase.CHECKING) null else t.progress,
                    color = when (t.phase) {
                        TorrentPhase.ERROR -> c.bad
                        TorrentPhase.SEEDING -> c.good
                        TorrentPhase.DOWNLOADING, TorrentPhase.METADATA -> c.accent
                        else -> c.textSecondary
                    },
                )
            }
            Text(
                if (t.phase == TorrentPhase.ERROR) t.error ?: phase else parts.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = when (t.phase) {
                    TorrentPhase.ERROR -> c.bad
                    TorrentPhase.WAITING_WIFI -> c.warn
                    else -> c.textSecondary
                },
                maxLines = 2,
            )
        }
        when (t.phase) {
            TorrentPhase.PAUSED, TorrentPhase.ERROR -> RowButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume), onToggle)
            TorrentPhase.COMPLETE -> Unit
            else -> RowButton(Icons.Rounded.Pause, stringResource(R.string.action_pause), onToggle)
        }
    }
}

@Composable
fun phaseText(p: TorrentPhase): String = stringResource(
    when (p) {
        TorrentPhase.METADATA -> R.string.torrent_metadata
        TorrentPhase.CHECKING -> R.string.torrent_checking
        TorrentPhase.DOWNLOADING -> R.string.status_downloading
        TorrentPhase.SEEDING -> R.string.torrent_seeding
        TorrentPhase.COMPLETE -> R.string.status_complete
        TorrentPhase.PAUSED -> R.string.status_paused
        TorrentPhase.WAITING_WIFI -> R.string.status_waiting_wifi
        TorrentPhase.ERROR -> R.string.status_error
    },
)

@Composable
fun RowButton(icon: ImageVector, label: String, onClick: () -> Unit) {
    val c = Ddm.colors
    IconButton(onClick = onClick, modifier = Modifier.semantics { contentDescription = label }) {
        Box(Modifier.size(40.dp).clip(RoundedCornerShape(20.dp)).background(c.accentSoft), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = c.accent, modifier = Modifier.size(22.dp))
        }
    }
}

/** A labelled value in a details sheet. */
@Composable
fun InfoLine(label: String, value: String) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 6.dp)) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
        Spacer(Modifier.height(2.dp))
        Text(value, style = MaterialTheme.typography.bodyMedium)
    }
}
