package ke.co.kavangi.dannex.ui.phone

import androidx.compose.animation.AnimatedVisibility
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
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.SdCardAlert
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.joinParts
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.DdmColors
import ke.co.kavangi.dannex.ui.theme.skyBrush

/** What the Now panel's round button does. */
private enum class Act { PAUSE, RESUME, START_QUEUE, NONE }

/**
 * The Downloads page's Now panel: a band of night sky over the list, saying at a glance what
 * moves (the speed, large, in the marquee's voice), how many there are, how much is here of how
 * much and for how long still, with the comet of everything unfinished crossing it, and the one
 * action that fits. While everything waits for a queue's hour, that hour is what it says. Below
 * the comet, only when there is something to say: the queue that starts next, and the phone's
 * free space when it is low. Its figures' height never changes as downloads come, go and finish.
 */
@Composable
fun NowPanel(
    ui: PhoneUi,
    fmt: Formats,
    onPauseAll: () -> Unit,
    onResumeAll: () -> Unit,
    modifier: Modifier = Modifier,
    onStartQueue: () -> Unit = {},
    onQueue: () -> Unit = {},
    onSpace: () -> Unit = {},
) {
    val c = Ddm.colors
    val context = LocalContext.current
    val t = ui.totals
    val running = t.running > 0
    val open = t.unfinished > 0
    val rests = ui.next?.takeIf { ui.restsUntilNext }
    val label = when {
        running -> stringResource(R.string.now_downloading)
        rests != null -> stringResource(R.string.now_next, rests.queue.label(context))
        open -> stringResource(R.string.now_waiting)
        else -> stringResource(R.string.now_all_done)
    }
    val big = when {
        running -> fmt.speed(t.speed)
        rests != null -> fmt.soon(rests.at)
        open -> pluralStringResource(R.plurals.unfinished_count, t.unfinished, t.unfinished)
        else -> pluralStringResource(R.plurals.items_count, ui.all, ui.all)
    }
    val sub = when {
        rests != null -> listOfNotNull(
            pluralStringResource(R.plurals.files_count, rests.files, rests.files),
            if (ui.nextSize > 0) fmt.size(ui.nextSize) else null,
        ).joinParts()
        open -> jointLine(t, fmt)
        else -> stringResource(R.string.now_done_text)
    }
    val act = when {
        running || (open && rests == null && t.paused + t.failed == 0) -> Act.PAUSE
        rests != null -> Act.START_QUEUE
        open -> Act.RESUME
        else -> Act.NONE
    }
    Column(
        Readable.then(modifier)
            .padding(horizontal = 12.dp, vertical = 6.dp)
            .clip(RoundedCornerShape(26.dp))
            .background(c.skyBrush())
            .stars(c)
            .testTag("now-panel"),
    ) {
        Column(
            Modifier.neverShrink("now").semantics(mergeDescendants = true) {}.padding(start = 20.dp, end = 12.dp, top = 16.dp, bottom = 18.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(label, style = MaterialTheme.typography.labelMedium, color = c.onSkySecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(big, style = MaterialTheme.typography.headlineLarge, color = c.onSky, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                when (act) {
                    Act.PAUSE -> SkyButton(Icons.Rounded.Pause, stringResource(R.string.action_pause_all), strong = false, onClick = onPauseAll)
                    Act.RESUME -> SkyButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume_all), strong = true, onClick = onResumeAll)
                    Act.START_QUEUE -> SkyButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_start_now), strong = true, onClick = onStartQueue)
                    Act.NONE -> Unit
                }
            }
            Text(sub, style = Ddm.figures, color = c.onSkySecondary, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(end = 8.dp))
            Spacer(Modifier.height(6.dp))
            // The comet of everything unfinished; a quiet line once all is done.
            CometProgress(
                progress = if (t.size > 0) t.done.toFloat() / t.size else if (open) 0f else 1f,
                flow = when {
                    running -> Flow.RUNNING
                    open -> Flow.PAUSED
                    else -> Flow.DONE
                },
                height = 8.dp,
                pace = paceOf(t.speed),
                track = c.onSky.copy(alpha = 0.14f),
                modifier = Modifier.padding(end = 8.dp),
            )
        }
        val next = ui.next?.takeIf { rests == null }
        AnimatedVisibility(next != null) {
            next?.let { SkyLine(Icons.Rounded.Schedule, it.words(context, fmt), tint = c.amber, onClick = onQueue) }
        }
        AnimatedVisibility(ui.lowSpace != null) {
            ui.lowSpace?.let { SkyLine(Icons.Rounded.SdCardAlert, stringResource(R.string.now_low_space, fmt.size(it)), tint = c.amber, onClick = onSpace) }
        }
    }
}

/** "3 running · 1 paused · 899 MB of 11 GB · 30 min left". */
@Composable
internal fun jointLine(t: Totals, fmt: Formats): String = listOfNotNull(
    if (t.running > 0) pluralStringResource(R.plurals.running_count, t.running, t.running) else null,
    if (t.waiting > 0) pluralStringResource(R.plurals.waiting_count, t.waiting, t.waiting) else null,
    if (t.paused > 0) pluralStringResource(R.plurals.paused_count, t.paused, t.paused) else null,
    if (t.failed > 0) pluralStringResource(R.plurals.failed_count, t.failed, t.failed) else null,
    if (t.size > 0) stringResource(R.string.done_of, fmt.size(t.done), fmt.size(t.size)) else null,
    if (t.running > 0) fmt.timeLeft(t.size, t.done, t.speed) else null,
).joinParts()

/** A few stars at the far end, as on DDM's icon. */
internal fun Modifier.stars(c: DdmColors): Modifier = drawBehind {
    val rtl = layoutDirection == LayoutDirection.Rtl
    val high = minOf(size.height, 170.dp.toPx())
    listOf(0.93f to 0.16f, 0.85f to 0.34f, 0.97f to 0.48f, 0.78f to 0.12f, 0.70f to 0.26f).forEachIndexed { i, (x, y) ->
        val px = if (rtl) 1f - x else x
        drawCircle(c.onSky.copy(alpha = if (i % 2 == 0) 0.55f else 0.3f), (if (i == 0) 2f else 1.4f).dp.toPx(), Offset(size.width * px, high * y))
    }
}

/** A round button on the night band: amber for go on ([strong]), a faint cream disc otherwise. */
@Composable
internal fun SkyButton(icon: ImageVector, label: String, strong: Boolean, onClick: () -> Unit) {
    val c = Ddm.colors
    IconButton(onClick = onClick, modifier = Modifier.size(56.dp).semantics { contentDescription = label }) {
        Box(
            Modifier.size(48.dp).clip(CircleShape).background(if (strong) c.action else c.onSky.copy(alpha = 0.14f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = if (strong) c.onAction else c.onSky, modifier = Modifier.size(26.dp))
        }
    }
    Spacer(Modifier.width(2.dp))
}

/** A line of the band that leads somewhere, under a hairline. */
@Composable
internal fun SkyLine(icon: ImageVector, text: String, tint: Color, onClick: () -> Unit) {
    val c = Ddm.colors
    Column {
        Box(Modifier.fillMaxWidth().padding(horizontal = 20.dp).height(0.7.dp).background(c.onSky.copy(alpha = 0.14f)))
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).padding(start = 20.dp, end = 16.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(12.dp))
            Text(text, style = MaterialTheme.typography.bodyMedium, color = c.onSky, modifier = Modifier.weight(1f))
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = c.onSkySecondary, modifier = Modifier.size(20.dp))
        }
    }
}
