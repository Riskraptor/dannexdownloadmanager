package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.LocalCompact

/** Cards and rows keep to a readable width on tablets and in landscape. */
val Readable = Modifier.widthIn(max = 720.dp).fillMaxWidth()

/** A card holding rows: a step above the page (a hairline round it on the light page). */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val c = Ddm.colors
    Column(
        Readable.then(modifier).padding(horizontal = 12.dp, vertical = if (LocalCompact.current) 4.dp else 6.dp)
            .clip(CardShape)
            .background(c.card)
            .then(if (c.dark) Modifier else Modifier.border(0.7.dp, c.divider, CardShape)),
        content = content,
    )
}

/**
 * One row of a card spread over list items (a long list scrolls row by row): rounded at the
 * top on the first, at the bottom on the last.
 */
@Composable
fun CardSegment(index: Int, count: Int, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val r = 22.dp
    val c = Ddm.colors
    val shape = RoundedCornerShape(
        topStart = if (index == 0) r else 0.dp, topEnd = if (index == 0) r else 0.dp,
        bottomStart = if (index == count - 1) r else 0.dp, bottomEnd = if (index == count - 1) r else 0.dp,
    )
    Column(
        Readable.then(modifier)
            .padding(start = 12.dp, end = 12.dp, top = if (index == 0) 6.dp else 0.dp, bottom = if (index == count - 1) 6.dp else 0.dp)
            .clip(shape)
            .background(c.card),
    ) {
        content()
        if (index < count - 1) Divider()
    }
}

@Composable
fun Divider(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(horizontal = 20.dp).height(0.7.dp).background(Ddm.colors.divider))
}

/** A section's name above its card: more room above it than below, a heading for TalkBack. */
@Composable
fun SectionHeader(text: String, modifier: Modifier = Modifier, trailing: (@Composable () -> Unit)? = null) {
    Row(
        Readable.then(modifier).padding(start = 28.dp, end = 20.dp, top = 22.dp, bottom = 4.dp).heightIn(min = 24.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.titleSmall.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
            color = Ddm.colors.textSecondary,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        trailing?.invoke()
    }
}

/** A coloured tile with an icon, as a settings row or a notice leads with: lit from above. */
@Composable
fun IconBadge(icon: ImageVector, tint: Color, size: Dp = 36.dp) {
    Box(
        Modifier.size(size).clip(RoundedCornerShape(size * 0.34f))
            .background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(lerp(tint, Color.White, 0.18f), tint))),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = Color.White, modifier = Modifier.size(size * 0.56f))
    }
}

/**
 * A row: its title, a summary under it (the current value in the accent colour, as One UI
 * shows a setting's value), something before and after it. Pressed, it darkens at once.
 */
@Composable
fun OneRow(
    title: String,
    modifier: Modifier = Modifier,
    summary: String? = null,
    summaryAccent: Boolean = false,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    enabled: Boolean = true,
    titleMaxLines: Int = 2,
    /** Between the title and the summary: more where both run over several lines. */
    gap: Dp = 2.dp,
    summaryMaxLines: Int = Int.MAX_VALUE,
    onLongClick: (() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    val c = Ddm.colors
    // Compact: less air round each row, never under a 48 dp target.
    val compact = LocalCompact.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val bg by animateColorAsState(if (pressed) c.cardPressed else Color.Transparent, label = "row-press")
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = if (compact) 52.dp else 60.dp)
            .background(bg)
            .then(
                if (onClick != null || onLongClick != null) {
                    Modifier.combinedClickable(
                        interactionSource = source,
                        indication = null,
                        enabled = enabled,
                        role = Role.Button,
                        onLongClick = onLongClick,
                        onClick = { onClick?.invoke() },
                    )
                } else {
                    Modifier
                },
            )
            .padding(horizontal = 20.dp, vertical = if (compact) 7.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(16.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(gap)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                color = if (enabled) c.text else c.textSecondary,
                maxLines = titleMaxLines,
                overflow = TextOverflow.Ellipsis,
            )
            if (!summary.isNullOrEmpty()) {
                Text(
                    summary,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (summaryAccent && enabled) c.accent else c.textSecondary,
                    maxLines = summaryMaxLines, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(12.dp))
            trailing()
        }
    }
}

/** A row that opens another screen: a quiet chevron at its end. */
@Composable
fun NavRow(title: String, summary: String? = null, leading: (@Composable () -> Unit)? = null, onClick: () -> Unit) =
    OneRow(
        title = title,
        summary = summary,
        summaryAccent = true,
        leading = leading,
        trailing = {
            Icon(
                Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                contentDescription = null,
                tint = Ddm.colors.textSecondary,
            )
        },
        onClick = onClick,
    )

/** A row with a switch: the whole row toggles it, as One UI's do. */
@Composable
fun SwitchRow(
    title: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    summary: String? = null,
    enabled: Boolean = true,
    leading: (@Composable () -> Unit)? = null,
) {
    val on = stringResource(R.string.ddm_on)
    val off = stringResource(R.string.ddm_off)
    OneRow(
        title = title,
        summary = summary,
        enabled = enabled,
        leading = leading,
        modifier = Modifier.semantics { stateDescription = if (checked) on else off },
        trailing = { DdmSwitch(checked, null, enabled) },
        onClick = { onChange(!checked) },
    )
}

@Composable
fun DdmSwitch(checked: Boolean, onChange: ((Boolean) -> Unit)?, enabled: Boolean = true) {
    val c = Ddm.colors
    Switch(
        checked = checked,
        onCheckedChange = onChange,
        enabled = enabled,
        colors = SwitchDefaults.colors(
            checkedThumbColor = Color.White,
            checkedTrackColor = c.accent,
            checkedBorderColor = Color.Transparent,
            uncheckedThumbColor = Color.White,
            uncheckedTrackColor = c.track,
            uncheckedBorderColor = Color.Transparent,
        ),
    )
}

/**
 * A calm rounded progress bar (a place in a video, free space). While [progress] isn't known
 * (null): the comet crossing it, as on every bar of DDM's whose end isn't known.
 */
@Composable
fun Progress(progress: Float?, modifier: Modifier = Modifier, color: Color = Ddm.colors.amber) {
    val c = Ddm.colors
    if (progress == null) {
        CometProgress(null, Flow.RUNNING, modifier, height = 5.dp)
    } else {
        val p by animateFloatAsState(progress.coerceIn(0f, 1f), spring(stiffness = 300f), label = "progress")
        LinearProgressIndicator(
            progress = { p },
            modifier = modifier.fillMaxWidth().height(5.dp).clip(CircleShape),
            color = color,
            trackColor = c.track,
            strokeCap = StrokeCap.Round,
            gapSize = 0.dp,
            drawStopIndicator = {},
        )
    }
}

/** The back arrow of a screen's small bar (mirrored for right-to-left languages). */
@Composable
fun BackButton(onBack: () -> Unit) {
    IconButton(onClick = onBack) {
        Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = stringResource(R.string.action_back))
    }
}

/** An icon button with its name for TalkBack. */
@Composable
fun ActionIcon(icon: ImageVector, label: String, enabled: Boolean = true, tint: Color = Color.Unspecified, onClick: () -> Unit) {
    IconButton(onClick = onClick, enabled = enabled) {
        Icon(icon, contentDescription = label, tint = if (tint == Color.Unspecified) Ddm.colors.text else tint)
    }
}

/**
 * An empty list's page: a small night scene ([scene]), what is missing, what to do. [waiting]:
 * the page says what is being waited for (a computer asked, a torrent looked up), and its comet
 * goes round the scene's thing.
 */
@Composable
fun EmptyState(
    title: String,
    text: String,
    modifier: Modifier = Modifier,
    scene: Scene = Scene.PHONE,
    waiting: Boolean = false,
    action: (@Composable () -> Unit)? = null,
) {
    Column(
        Readable.then(modifier).padding(horizontal = 32.dp, vertical = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        CometScene(scene, size = 156.dp, waiting = waiting)
        Spacer(Modifier.height(2.dp))
        Text(title, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center)
        Text(text, style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary, textAlign = TextAlign.Center)
        if (action != null) {
            Spacer(Modifier.height(6.dp))
            action()
        }
    }
}

/** A placeholder row while data comes (no spinner): the row's own shape, a light sweeping over it. */
@Composable
fun Skeleton(modifier: Modifier = Modifier) = SkeletonRow(modifier, bar = false)

/** The screen's main action: the comet's amber, ink on it. */
@Composable
fun PillButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, icon: ImageVector? = null, onClick: () -> Unit) {
    val c = Ddm.colors
    // Compact: less air round each row, never under a 48 dp target.
    val compact = LocalCompact.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.96f else 1f, label = "pill-press")
    Row(
        modifier
            .scale(scale)
            .heightIn(min = 52.dp)
            .clip(CircleShape)
            .background(if (enabled) c.action else c.track)
            .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 28.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.onAction else c.textSecondary, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (enabled) c.onAction else c.textSecondary, textAlign = TextAlign.Center)
    }
}

/** A quieter button: tinted, for the second action. */
@Composable
fun SoftButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, icon: ImageVector? = null, onClick: () -> Unit) {
    val c = Ddm.colors
    Row(
        modifier
            .heightIn(min = 48.dp)
            .clip(CircleShape)
            .background(c.accentSoft)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 22.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = c.accent, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (enabled) c.accent else c.textSecondary, textAlign = TextAlign.Center)
    }
}

/**
 * A small round chip that filters a list: a 40 dp pill in a 48 dp tap area (the room above and
 * below it takes the finger too), darker while pressed, a tick under the finger when chosen.
 */
@Composable
fun FilterChip(text: String, selected: Boolean, count: Int? = null, onClick: () -> Unit) {
    val c = Ddm.colors
    val haptics = androidx.compose.ui.platform.LocalHapticFeedback.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val bg by animateColorAsState(
        when {
            selected -> c.accent
            pressed -> c.cardPressed
            else -> c.card
        },
        label = "chip",
    )
    val fg by animateColorAsState(if (selected) c.onAccent else c.text, label = "chip-text")
    Box(
        Modifier
            .heightIn(min = 48.dp)
            .clickable(interactionSource = source, indication = null, role = Role.Tab) {
                if (!selected) haptics.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.SegmentTick)
                onClick()
            }
            .semantics {
                contentDescription = if (count == null) text else "$text, $count"
                this.selected = selected
            },
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .clip(CircleShape)
                .background(bg)
                .then(if (selected) Modifier else Modifier.border(0.7.dp, c.divider, CircleShape))
                .heightIn(min = 40.dp)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            Text(text, style = MaterialTheme.typography.labelLarge, color = fg)
            // How many it has: the same size of figure whatever the number, quieter than its name.
            if (count != null) {
                Text(
                    count.toString(),
                    style = MaterialTheme.typography.labelMedium.copy(fontFeatureSettings = "tnum"),
                    color = if (selected) fg.copy(alpha = 0.85f) else c.textSecondary,
                )
            }
        }
    }
}
