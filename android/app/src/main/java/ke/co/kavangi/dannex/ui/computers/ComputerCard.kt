package ke.co.kavangi.dannex.ui.computers

import android.text.format.DateFormat
import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.WifiOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.ui.linkText
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SkeletonFigures
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.reducedMotion
import ke.co.kavangi.dannex.ui.oneui.settled
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.runtime.getValue
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.Stroke
import ke.co.kavangi.dannex.ui.phone.paceOf
import ke.co.kavangi.dannex.ui.theme.Ddm

/** Where a computer stands, in one of three words the person can act on. */
enum class Reach { CONNECTED, AWAY, NEVER }

/** Connected now; away (it answered before); or never reached since it was paired. */
fun reachOf(s: ComputerState): Reach = when {
    s.link == Link.CONNECTED -> Reach.CONNECTED
    s.list == null && s.computer.lastSeen <= s.computer.pairedAt + 60_000 -> Reach.NEVER
    else -> Reach.AWAY
}

/** It doesn't answer (asked, and no answer came): what is sent to it waits for it. */
fun awayNow(s: ComputerState): Boolean = s.link == Link.OFFLINE

/** When it last answered: a time today ("15:42"), else a day ("3 Dec"). */
@Composable
fun lastSeenText(at: Long): String {
    val context = LocalContext.current
    return if (DateUtils.isToday(at)) DateFormat.getTimeFormat(context).format(java.util.Date(at))
    else DateUtils.formatDateTime(context, at, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
}

/** Its state's headline: "Connected", "Away since 15:42", "Not reached since pairing". */
@Composable
fun reachText(s: ComputerState): Pair<String, Color> {
    val c = Ddm.colors
    return when (reachOf(s)) {
        Reach.CONNECTED -> linkText(s) to c.good
        Reach.NEVER -> stringResource(R.string.computer_never_reached) to c.warn
        Reach.AWAY -> when (s.link) {
            Link.CONNECTING, Link.LOOKING -> linkText(s) to c.textSecondary
            else -> stringResource(R.string.computer_away_since, lastSeenText(s.computer.lastSeen)) to c.textSecondary
        }
    }
}

/**
 * A computer's picture: a screen on a plum tile, its state as a dot in the corner. While it is
 * being reached or looked for on the network, a calm ring goes out from the dot, again and again.
 */
@Composable
fun ComputerAvatar(s: ComputerState, size: Dp = 52.dp) {
    val c = Ddm.colors
    val seeking = s.link == Link.CONNECTING || s.link == Link.LOOKING
    val dot = when (s.link) {
        Link.CONNECTED -> c.good
        Link.CONNECTING, Link.LOOKING -> c.warn
        Link.OFFLINE -> c.textSecondary
    }
    Box(Modifier.size(size)) {
        Box(
            Modifier.size(size).clip(RoundedCornerShape(size * 0.32f))
                .background(Brush.verticalGradient(listOf(c.plum.copy(alpha = if (c.dark) 0.42f else 0.24f), c.plum.copy(alpha = if (c.dark) 0.16f else 0.10f)))),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.Computer, contentDescription = null, tint = c.plum, modifier = Modifier.size(size * 0.5f))
        }
        Box(
            Modifier.align(Alignment.BottomEnd).size(size * 0.3f).seekingRing(seeking, dot).clip(CircleShape).background(c.card).padding(size * 0.05f),
        ) { Box(Modifier.matchParentSize().clip(CircleShape).background(dot)) }
    }
}

/** A ring going out from what it draws round and fading, every 1.6 s, while [on] (and animations are on). */
private fun Modifier.seekingRing(on: Boolean, color: Color): Modifier = composed {
    if (!on || reducedMotion()) return@composed this
    val t = rememberInfiniteTransition(label = "seeking")
    val p by t.animateFloat(0f, 1f, infiniteRepeatable(tween(1_600, easing = LinearOutSlowInEasing)), label = "seeking-ring")
    drawBehind {
        val r = size.minDimension / 2
        drawCircle(color.copy(alpha = 0.55f * (1f - p)), r * (1f + 0.9f * p), style = Stroke(1.5.dp.toPx()))
    }
}

/** One figure of a computer: the value large, what it is under it. */
@Composable
private fun Figure(value: String, label: String, modifier: Modifier) {
    val c = Ddm.colors
    Column(
        modifier.clip(RoundedCornerShape(14.dp)).background(if (c.dark) c.page.copy(alpha = 0.6f) else c.page).padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Text(value, style = MaterialTheme.typography.titleMedium.copy(fontFeatureSettings = "tnum"), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(label, style = MaterialTheme.typography.labelSmall, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A connected computer's figures (its speed, what runs, its free space) and its running downloads. */
@Composable
fun ComputerFigures(s: ComputerState, fmt: Formats, downloads: Int = 3) {
    val l = s.list ?: return
    val running = l.downloads.filter { it.isRunning }
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Figure(fmt.speed(l.speed), stringResource(R.string.computer_stat_speed), Modifier.weight(1f))
        Figure(fmt.count(running.size.toLong()), stringResource(R.string.computer_stat_running), Modifier.weight(1f))
        Figure(l.free?.let { fmt.size(it) } ?: "—", stringResource(R.string.computer_stat_free), Modifier.weight(1f))
    }
    running.take(downloads).forEach { d ->
        Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 12.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(d.file, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Spacer(Modifier.width(8.dp))
                Text(fmt.speed(d.speed), style = Ddm.figures, color = Ddm.colors.text, maxLines = 1)
            }
            CometProgress(d.size?.takeIf { it > 0 }?.let { d.downloaded.toFloat() / it }, Flow.RUNNING, height = 5.dp, pace = paceOf(d.speed))
        }
    }
}

/**
 * Why a computer can't be reached, and the fix: join its Wi-Fi, check DDM is running, pair again.
 * Shown only once that lasts (a missed answer doesn't bring it and take it away).
 */
@Composable
fun ComputerFix(s: ComputerState, onRetry: () -> Unit, onPair: () -> Unit, lasting: Boolean = settled(s.link != Link.CONNECTED)) {
    val c = Ddm.colors
    val context = LocalContext.current
    if (!lasting) return
    val forgotten = s.failure == Failure.NOT_PAIRED || s.failure == Failure.UNTRUSTED
    val (icon, text) = when {
        forgotten -> Icons.Rounded.LinkOff to stringResource(if (s.failure == Failure.NOT_PAIRED) R.string.offline_forgotten_help else R.string.link_untrusted)
        s.noLocalNetwork -> Icons.Rounded.WifiOff to stringResource(R.string.offline_wifi_help)
        else -> Icons.Rounded.PowerSettingsNew to stringResource(R.string.offline_help)
    }
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp).clip(RoundedCornerShape(16.dp))
            .background(if (c.dark) c.page.copy(alpha = 0.6f) else c.page)
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(icon, contentDescription = null, tint = if (forgotten) c.bad else c.warn, modifier = Modifier.size(22.dp))
            Spacer(Modifier.width(12.dp))
            Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            when {
                forgotten -> PillButton(stringResource(R.string.action_pair_again), onClick = onPair)
                s.noLocalNetwork -> {
                    PillButton(stringResource(R.string.action_wifi)) { ke.co.kavangi.dannex.core.SystemPages.wifi(context) }
                    SoftButton(stringResource(R.string.action_try_again), onClick = onRetry)
                }
                else -> {
                    SoftButton(stringResource(R.string.action_try_again), onClick = onRetry)
                    SoftButton(stringResource(R.string.action_scan_again), onClick = onPair)
                }
            }
        }
    }
}

/**
 * A paired computer in the Computers tab: its picture and name, where it stands in words the
 * person can act on (connected, away since…, never reached), its figures while connected, the fix
 * while it isn't. Its height grows with what it says and never shrinks under the finger.
 */
@Composable
fun ComputerCard(s: ComputerState, fmt: Formats, onOpen: () -> Unit, onRetry: () -> Unit, onPair: () -> Unit) {
    val c = Ddm.colors
    val (status, tint) = reachText(s)
    Card(Modifier.neverShrink(s.id).testTag("computer-${s.id}")) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onOpen).heightIn(min = 76.dp).padding(start = 16.dp, end = 10.dp, top = 14.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ComputerAvatar(s)
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(s.computer.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
                Text(status, style = MaterialTheme.typography.bodySmall, color = tint, maxLines = 2)
                if (reachOf(s) != Reach.CONNECTED && s.link == Link.OFFLINE) {
                    Text(linkText(s), style = MaterialTheme.typography.bodySmall, color = c.textSecondary, maxLines = 2)
                }
            }
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = c.textSecondary)
        }
        val lasting = settled(s.link != Link.CONNECTED)
        when {
            // A moment without an answer keeps the last figures (no flicker for a missed answer).
            s.link == Link.CONNECTED || (!lasting && s.list != null) -> ComputerFigures(s, fmt)
            // Being reached the first time: its figures' shapes until they come.
            !lasting -> SkeletonFigures(Modifier.padding(horizontal = 16.dp))
            else -> ComputerFix(s, onRetry, onPair, lasting)
        }
        Spacer(Modifier.size(16.dp))
    }
}

/** An icon on a small round plum ground (the outbox line). */
@Composable
fun PlumBadge(icon: ImageVector) {
    val c = Ddm.colors
    Box(Modifier.size(36.dp).clip(RoundedCornerShape(12.dp)).background(c.plumSoft), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = c.plum, modifier = Modifier.size(20.dp))
    }
}
