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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush

/**
 * The Phone tab's Now panel: a band of night sky over the list, saying at a glance what moves
 * (the speed, large, in the marquee's voice), how much is left and for how long, with the comet
 * of everything unfinished crossing it, and the one action that fits (pause all, go on).
 * Its height never changes as downloads come, go and finish.
 */
@Composable
fun NowPanel(ui: PhoneUi, fmt: Formats, onPauseAll: () -> Unit, onResumeAll: () -> Unit, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val running = ui.running > 0
    val open = ui.unfinished > 0
    val left = (ui.activeSize - ui.activeDone).coerceAtLeast(0)
    val label = stringResource(
        when {
            running -> R.string.now_downloading
            open -> R.string.now_waiting
            else -> R.string.now_all_done
        },
    )
    val big = when {
        running -> fmt.speed(ui.speed)
        open -> pluralStringResource(R.plurals.unfinished_count, ui.unfinished, ui.unfinished)
        else -> pluralStringResource(R.plurals.items_count, ui.all, ui.all)
    }
    val sub = when {
        running -> listOfNotNull(
            pluralStringResource(R.plurals.running_count, ui.running, ui.running),
            if (ui.activeSize > 0) stringResource(R.string.now_left, fmt.size(left)) else null,
            ke.co.kavangi.dannex.core.Units.secondsLeft(ui.activeSize, ui.activeDone, ui.speed)?.let { fmt.duration(it) },
        ).joinToString(" · ")
        open -> if (ui.activeSize > 0) stringResource(R.string.now_left, fmt.size(left)) else stringResource(R.string.now_waiting_text)
        else -> stringResource(R.string.now_done_text)
    }
    Box(
        Readable.then(modifier)
            .padding(horizontal = 12.dp, vertical = 6.dp)
            .neverShrink("now")
            .clip(RoundedCornerShape(26.dp))
            .background(c.skyBrush())
            .drawBehind {
                // A few stars at the far end, as on DDM's icon.
                val rtl = layoutDirection == LayoutDirection.Rtl
                listOf(0.93f to 0.16f, 0.85f to 0.34f, 0.97f to 0.48f, 0.78f to 0.12f, 0.70f to 0.26f).forEachIndexed { i, (x, y) ->
                    val px = if (rtl) 1f - x else x
                    drawCircle(c.onSky.copy(alpha = if (i % 2 == 0) 0.55f else 0.3f), (if (i == 0) 2f else 1.4f).dp.toPx(), Offset(size.width * px, size.height * y))
                }
            }
            .semantics(mergeDescendants = true) {}
            .testTag("now-panel")
            .padding(start = 20.dp, end = 12.dp, top = 16.dp, bottom = 18.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(label, style = MaterialTheme.typography.labelMedium, color = c.onSkySecondary)
                    Text(
                        big,
                        style = MaterialTheme.typography.headlineLarge,
                        color = c.onSky,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(sub, style = Ddm.figures, color = c.onSkySecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                when {
                    running -> SkyButton(Icons.Rounded.Pause, stringResource(R.string.action_pause_all), strong = false, onClick = onPauseAll)
                    open -> SkyButton(Icons.Rounded.PlayArrow, stringResource(R.string.action_resume_all), strong = true, onClick = onResumeAll)
                    else -> Unit
                }
            }
            Spacer(Modifier.height(8.dp))
            // The comet of everything unfinished; a quiet line once all is done.
            CometProgress(
                progress = if (ui.activeSize > 0) ui.activeDone.toFloat() / ui.activeSize else if (open) 0f else 1f,
                flow = when {
                    running -> Flow.RUNNING
                    open -> Flow.PAUSED
                    else -> Flow.DONE
                },
                height = 8.dp,
                pace = paceOf(ui.speed),
                track = c.onSky.copy(alpha = 0.14f),
                modifier = Modifier.padding(end = 8.dp),
            )
        }
    }
}

/** A round button on the night band: amber for go on ([strong]), a faint cream ring otherwise. */
@Composable
private fun SkyButton(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, strong: Boolean, onClick: () -> Unit) {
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
