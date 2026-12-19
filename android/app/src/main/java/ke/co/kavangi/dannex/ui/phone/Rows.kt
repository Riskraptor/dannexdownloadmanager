package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.Archive
import androidx.compose.material.icons.rounded.AudioFile
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A file's kind: its icon and its colour (video, sound, app, archive…). */
fun kindLook(name: String, torrent: Boolean = false): Pair<ImageVector, Color> = when {
    torrent -> Icons.Rounded.Hub to Color(0xFF8B6CFF)
    else -> when (MediaKinds.kind(name)) {
        MediaKinds.Kind.VIDEO -> Icons.Rounded.Movie to Color(0xFFFF5A5F)
        MediaKinds.Kind.AUDIO -> Icons.Rounded.AudioFile to Color(0xFFFF9A3D)
        MediaKinds.Kind.IMAGE -> Icons.Rounded.Image to Color(0xFF2FBF7A)
        MediaKinds.Kind.ARCHIVE -> Icons.Rounded.Archive to Color(0xFFC9A04E)
        MediaKinds.Kind.DOCUMENT -> Icons.Rounded.Description to Color(0xFF4A8CFF)
        MediaKinds.Kind.APP -> Icons.Rounded.Android to Color(0xFF3DBA6F)
        MediaKinds.Kind.TORRENT -> Icons.Rounded.Hub to Color(0xFF8B6CFF)
        MediaKinds.Kind.OTHER -> Icons.AutoMirrored.Rounded.InsertDriveFile to Color(0xFF8A93B8)
    }
}

/** A file's kind as a tile lit from above in its colour (a check on DDM's blue when ticked). */
@Composable
fun KindIcon(name: String, torrent: Boolean = false, selected: Boolean = false, size: Dp = 46.dp) {
    val c = Ddm.colors
    val (icon, tint) = kindLook(name, torrent)
    val shape = RoundedCornerShape(size * 0.33f)
    if (selected) {
        Box(Modifier.size(size).clip(shape).background(c.accent), contentAlignment = Alignment.Center) {
            Icon(Icons.Rounded.Check, contentDescription = null, tint = c.onAccent, modifier = Modifier.size(size * 0.54f))
        }
        return
    }
    val top = tint.copy(alpha = if (c.dark) 0.34f else 0.20f)
    val bottom = tint.copy(alpha = if (c.dark) 0.14f else 0.08f)
    Box(
        Modifier.size(size).clip(shape).background(Brush.verticalGradient(listOf(top, bottom))),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = if (c.dark) lerp(tint, Color.White, 0.18f) else tint, modifier = Modifier.size(size * 0.52f))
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
        DownloadState.RUNNING -> if (live?.step != null) stepText(live, fmt) to null else {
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
        DownloadState.WAITING ->
            stringResource((ke.co.kavangi.dannex.downloads.Hold.of(d.error) ?: ke.co.kavangi.dannex.downloads.Hold.NETWORK).words) to c.warn
        DownloadState.PAUSED -> listOfNotNull(
            stringResource(if (d.error == ke.co.kavangi.dannex.downloads.Receiving.CONFIRM) R.string.status_waits_save else R.string.status_paused),
            if (size > 0) fmt.percent(done, size) else null,
            if (size > 0) stringResource(R.string.done_of, fmt.size(done), fmt.size(size)) else null,
        ).joinToString(" · ") to null
        DownloadState.ERROR -> problem(d.error) to c.bad
    }
}

/**
 * A row's readings: where it is (at the start), how fast it goes (at the end, its own colour) and
 * for how long still (under the speed).
 */
private data class Reading(val where: String, val pace: String?, val tint: Color?, val paceTint: Color?, val time: String? = null)

@Composable
private fun downloadReading(e: Entry.Download, fmt: Formats, problem: (String?) -> String): Reading {
    val c = Ddm.colors
    val d = e.d
    val live = e.live
    val done = live?.done ?: d.done
    val size = if (d.size > 0) d.size else live?.size ?: -1
    return when (d.state) {
        DownloadState.RUNNING -> if (live == null) {
            Reading(stringResource(R.string.status_connecting), null, null, null)
        } else if (live.step != null) {
            Reading(stepText(live, fmt), fmt.speed(live.speed).takeIf { live.step == Live.Step.RECORDING }, null, c.text)
        } else if (live.finishing) {
            // Moved to its folder (or numbered, or checked): a moment, said so.
            Reading(stringResource(R.string.status_finishing), null, null, null)
        } else {
            val where = listOfNotNull(
                if (size > 0) fmt.percent(done, size) else null,
                if (size > 0) stringResource(R.string.done_of, fmt.size(done), fmt.size(size)) else fmt.size(done),
            ).joinToString(" · ")
            Reading(where, fmt.speed(live.speed), null, c.text, ke.co.kavangi.dannex.core.Units.secondsLeft(size, done, live.speed)?.let { fmt.duration(it) })
        }
        DownloadState.DONE -> Reading(fmt.size(d.size.coerceAtLeast(d.done)), stringResource(R.string.status_complete), null, c.good)
        else -> downloadLine(e, fmt, problem).let { (text, tint) -> Reading(text, null, tint, null) }
    }
}

/** What a video's download does when it isn't simply fetching: looked up, recorded, put together. */
@Composable
private fun stepText(live: Live, fmt: Formats): String = when (live.step) {
    Live.Step.RECORDING -> stringResource(R.string.status_recording, ltr(Units.clock(live.recorded)), fmt.size(live.done))
    Live.Step.JOINING -> stringResource(R.string.status_joining)
    else -> stringResource(R.string.status_looking_up)
}

/** How a download's bar moves for its state. */
fun flowOf(state: DownloadState): Flow = when (state) {
    DownloadState.RUNNING -> Flow.RUNNING
    DownloadState.QUEUED, DownloadState.WAITING -> Flow.WAITING
    DownloadState.PAUSED -> Flow.PAUSED
    DownloadState.ERROR -> Flow.ERROR
    DownloadState.DONE -> Flow.DONE
}

/** How lively a comet is for [speed] bytes a second (a good connection, ~8 MB/s, is the top). */
fun paceOf(speed: Long): Float = (kotlin.math.ln(1.0 + speed / 65_536.0) / kotlin.math.ln(1.0 + 128.0)).toFloat().coerceIn(0f, 1f)

/** Its two readings under the bar: where it is, and its speed (or Complete) at the end. */
@Composable
private fun ReadingLine(r: Reading) {
    val c = Ddm.colors
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
        Text(
            r.where,
            style = Ddm.figures,
            color = r.tint ?: c.textSecondary,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (r.pace != null) {
            Spacer(Modifier.width(10.dp))
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    r.pace,
                    style = Ddm.figures.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                    color = r.paceTint ?: c.text,
                    maxLines = 1,
                )
                if (r.time != null) Text(r.time, style = Ddm.figures, color = c.textSecondary, maxLines = 1)
            }
        }
    }
}

/** "Sent by Studio PC" (and, while it comes, how: over Wi-Fi, direct, through the relay): a small plum label. */
@Composable
fun FromLabel(name: String, via: String? = null) {
    val c = Ddm.colors
    Row(
        Modifier.clip(CircleShape).background(c.plumSoft).padding(start = 8.dp, end = 10.dp, top = 3.dp, bottom = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Computer, contentDescription = null, tint = c.plum, modifier = Modifier.size(14.dp))
        Spacer(Modifier.width(5.dp))
        Text(
            stringResource(R.string.sent_by, name) + (via?.let { " · $it" } ?: ""),
            style = MaterialTheme.typography.labelSmall, color = c.plum, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * A download in the list: its kind, its name, its comet (while it isn't done), where it is and
 * how fast it goes, who sent it. One that finishes in front of the person sparks once.
 */
@Composable
fun DownloadRow(
    e: Entry.Download,
    fmt: Formats,
    problem: (String?) -> String,
    selected: Boolean,
    from: String?,
    via: String? = null,
    onToggle: () -> Unit,
) {
    val d = e.d
    val size = if (d.size > 0) d.size else e.live?.size ?: -1
    val done = e.live?.done ?: d.done
    // Finished while shown (not one that was already done when the list came): one spark.
    val shownAs = remember(d.id) { d.state }
    val justDone = shownAs != DownloadState.DONE && d.state == DownloadState.DONE
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.spark(justDone)) { KindIcon(d.fileName, selected = selected) }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(d.fileName, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (d.state != DownloadState.DONE) {
                CometProgress(
                    progress = if (size > 0) done.toFloat() / size else if (d.state == DownloadState.RUNNING) null else 0f,
                    flow = flowOf(d.state),
                    pace = paceOf(e.live?.speed ?: 0),
                )
            }
            ReadingLine(downloadReading(e, fmt, problem))
            if (from != null) FromLabel(from, via.takeIf { d.state == DownloadState.RUNNING })
        }
        Spacer(Modifier.width(4.dp))
        when (d.state) {
            DownloadState.RUNNING, DownloadState.QUEUED, DownloadState.WAITING ->
                RowButton(Icons.Rounded.Pause, stringResource(R.string.action_pause), onClick = onToggle)
            DownloadState.PAUSED -> if (d.error == ke.co.kavangi.dannex.downloads.Receiving.CONFIRM) {
                RowButton(Icons.Rounded.Download, stringResource(R.string.action_save), strong = true, onClick = onToggle)
            } else {
                RowButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume), strong = true, onClick = onToggle)
            }
            DownloadState.ERROR -> RowButton(Icons.Rounded.Refresh, stringResource(R.string.action_retry), tint = Ddm.colors.bad, onClick = onToggle)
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
    if (t.active) parts += pluralStringResource(R.plurals.peers_count, t.peers, t.peers)
    val pace = when (t.phase) {
        TorrentPhase.DOWNLOADING -> fmt.speed(t.downSpeed)
        TorrentPhase.SEEDING -> stringResource(R.string.upload_speed, fmt.speed(t.upSpeed))
        TorrentPhase.COMPLETE -> stringResource(R.string.status_complete)
        else -> null
    }
    val shownAs = remember(t.hash) { t.phase }
    val justDone = shownAs != TorrentPhase.COMPLETE && shownAs != TorrentPhase.SEEDING && e.finished
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.spark(justDone)) { KindIcon(t.name, torrent = true, selected = selected) }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(t.name, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (t.phase != TorrentPhase.COMPLETE) {
                CometProgress(
                    progress = if (t.phase == TorrentPhase.METADATA || t.phase == TorrentPhase.CHECKING || t.phase == TorrentPhase.MOVING) null else t.progress,
                    flow = when (t.phase) {
                        TorrentPhase.ERROR -> Flow.ERROR
                        TorrentPhase.SEEDING -> Flow.DONE
                        TorrentPhase.DOWNLOADING, TorrentPhase.METADATA, TorrentPhase.CHECKING, TorrentPhase.MOVING -> Flow.RUNNING
                        TorrentPhase.WAITING_WIFI -> Flow.WAITING
                        else -> Flow.PAUSED
                    },
                    pace = paceOf(t.downSpeed),
                )
            }
            ReadingLine(
                Reading(
                    if (t.phase == TorrentPhase.ERROR) t.error ?: phase else parts.joinToString(" · "),
                    pace,
                    when (t.phase) {
                        TorrentPhase.ERROR -> c.bad
                        TorrentPhase.WAITING_WIFI -> c.warn
                        else -> null
                    },
                    if (t.phase == TorrentPhase.COMPLETE || t.phase == TorrentPhase.SEEDING) c.good else c.text,
                    if (t.phase == TorrentPhase.DOWNLOADING) ke.co.kavangi.dannex.core.Units.secondsLeft(t.size, t.done, t.downSpeed)?.let { fmt.duration(it) } else null,
                ),
            )
        }
        Spacer(Modifier.width(4.dp))
        when (t.phase) {
            TorrentPhase.PAUSED, TorrentPhase.ERROR -> RowButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume), strong = true, onClick = onToggle)
            TorrentPhase.COMPLETE, TorrentPhase.MOVING -> Unit
            else -> RowButton(Icons.Rounded.Pause, stringResource(R.string.action_pause), onClick = onToggle)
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
        TorrentPhase.MOVING -> R.string.torrent_moving
    },
)

/**
 * A row's own action, round: quiet for pause, the comet's amber for go on ([strong]), its own
 * colour for a retry ([tint]). 48 dp to touch.
 */
@Composable
fun RowButton(icon: ImageVector, label: String, strong: Boolean = false, tint: Color? = null, onClick: () -> Unit) {
    val c = Ddm.colors
    val bg = when {
        strong -> c.action
        tint != null -> tint.copy(alpha = 0.14f)
        else -> c.accentSoft
    }
    val fg = when {
        strong -> c.onAction
        tint != null -> tint
        else -> c.accent
    }
    IconButton(onClick = onClick, modifier = Modifier.semantics { contentDescription = label }) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(bg), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = fg, modifier = Modifier.size(22.dp))
        }
    }
}

/** A labelled value in a details sheet. */
@Composable
fun InfoLine(label: String, value: String, action: String? = null, note: String? = null, onAction: (() -> Unit)? = null) {
    // With an action the whole line is its button (a thumb's width tall), the action's word at its end.
    val tap = if (action != null && onAction != null) Modifier.heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = action, onClick = onAction) else Modifier
    Row(tap.fillMaxWidth().padding(horizontal = 24.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
            Spacer(Modifier.height(2.dp))
            Text(value, style = MaterialTheme.typography.bodyMedium)
            if (note != null) {
                Spacer(Modifier.height(2.dp))
                Text(note, style = MaterialTheme.typography.bodySmall, color = Ddm.colors.bad)
            }
        }
        if (action != null && onAction != null) {
            Spacer(Modifier.width(12.dp))
            Text(action, style = MaterialTheme.typography.labelLarge, color = Ddm.colors.accent)
        }
    }
}
