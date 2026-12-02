package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Image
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm

/** Cards and rows keep to a readable width on tablets and in landscape. */
val Readable = Modifier.widthIn(max = 720.dp).fillMaxWidth()

/** A card holding rows, as One UI groups its settings. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Readable.then(modifier).padding(horizontal = 12.dp, vertical = 6.dp)
            .clip(CardShape)
            .background(Ddm.colors.card),
        content = content,
    )
}

/**
 * One row of a card spread over list items (a long list scrolls row by row): rounded at the
 * top on the first, at the bottom on the last.
 */
@Composable
fun CardSegment(index: Int, count: Int, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val r = 26.dp
    val shape = RoundedCornerShape(
        topStart = if (index == 0) r else 0.dp, topEnd = if (index == 0) r else 0.dp,
        bottomStart = if (index == count - 1) r else 0.dp, bottomEnd = if (index == count - 1) r else 0.dp,
    )
    Column(
        Readable.then(modifier)
            .padding(start = 12.dp, end = 12.dp, top = if (index == 0) 6.dp else 0.dp, bottom = if (index == count - 1) 6.dp else 0.dp)
            .clip(shape)
            .background(Ddm.colors.card),
    ) {
        content()
        if (index < count - 1) Divider()
    }
}

@Composable
fun Divider(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(horizontal = 20.dp).height(0.7.dp).background(Ddm.colors.divider))
}

/** A section's name above its card, small and quiet. */
@Composable
fun SectionHeader(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = Ddm.colors.textSecondary,
        modifier = Readable.then(modifier).padding(start = 32.dp, end = 32.dp, top = 18.dp, bottom = 2.dp),
    )
}

/** A colored round badge with an icon, as One UI's settings rows lead with. */
@Composable
fun IconBadge(icon: ImageVector, tint: Color, size: Dp = 34.dp) {
    Box(Modifier.size(size).clip(CircleShape).background(tint), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = Color.White, modifier = Modifier.size(size * 0.58f))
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
    onLongClick: (() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    val c = Ddm.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val bg by animateColorAsState(if (pressed) c.cardPressed else Color.Transparent, label = "row-press")
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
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
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(16.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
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

/** A thin rounded progress bar; indeterminate when [progress] is null. */
@Composable
fun Progress(progress: Float?, modifier: Modifier = Modifier, color: Color = Ddm.colors.accent) {
    val c = Ddm.colors
    if (progress == null) {
        LinearProgressIndicator(
            modifier = modifier.fillMaxWidth().height(4.dp).clip(CircleShape),
            color = color,
            trackColor = c.track,
            strokeCap = StrokeCap.Round,
        )
    } else {
        val p by animateFloatAsState(progress.coerceIn(0f, 1f), spring(stiffness = 300f), label = "progress")
        LinearProgressIndicator(
            progress = { p },
            modifier = modifier.fillMaxWidth().height(4.dp).clip(CircleShape),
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

/** A large, quiet page for an empty list: the Comet, what is missing, what to do. */
@Composable
fun EmptyState(title: String, text: String, modifier: Modifier = Modifier, action: (@Composable () -> Unit)? = null) {
    Column(
        Readable.then(modifier).padding(horizontal = 36.dp, vertical = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(88.dp))
        Spacer(Modifier.height(4.dp))
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Text(text, style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary, textAlign = TextAlign.Center)
        if (action != null) {
            Spacer(Modifier.height(6.dp))
            action()
        }
    }
}

/**
 * A placeholder row while data comes (no spinner): grey shapes where the icon and the text
 * will be, softly pulsing.
 */
@Composable
fun Skeleton(modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val pulse = androidx.compose.animation.core.rememberInfiniteTransition(label = "skeleton")
    val alpha by pulse.animateFloat(
        initialValue = 0.45f,
        targetValue = 0.9f,
        animationSpec =
        androidx.compose.animation.core.infiniteRepeatable(
            androidx.compose.animation.core.tween<Float>(800),
            androidx.compose.animation.core.RepeatMode.Reverse,
        ),
        label = "skeleton-alpha",
    )
    Row(modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)).background(c.track.copy(alpha = alpha)))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(Modifier.fillMaxWidth(0.8f).height(12.dp).clip(CircleShape).background(c.track.copy(alpha = alpha)))
            Box(Modifier.fillMaxWidth(0.5f).height(10.dp).clip(CircleShape).background(c.track.copy(alpha = alpha)))
        }
    }
}

/** One UI's filled, rounded button: the screen's main action. */
@Composable
fun PillButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, icon: ImageVector? = null, onClick: () -> Unit) {
    val c = Ddm.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.96f else 1f, label = "pill-press")
    Row(
        modifier
            .scale(scale)
            .heightIn(min = 52.dp)
            .clip(CircleShape)
            .background(if (enabled) c.accent else c.track)
            .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 28.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.onAccent else c.textSecondary, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (enabled) c.onAccent else c.textSecondary)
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
        Text(text, style = MaterialTheme.typography.labelLarge, color = if (enabled) c.accent else c.textSecondary)
    }
}

/** A small round chip that filters a list. */
@Composable
fun FilterChip(text: String, selected: Boolean, onClick: () -> Unit) {
    val c = Ddm.colors
    val bg by animateColorAsState(if (selected) c.accent else c.card, label = "chip")
    val fg by animateColorAsState(if (selected) c.onAccent else c.text, label = "chip-text")
    Text(
        text,
        style = MaterialTheme.typography.labelLarge,
        color = fg,
        modifier = Modifier
            .clip(CircleShape)
            .background(bg)
            .then(if (selected) Modifier else Modifier.border(0.7.dp, c.divider, CircleShape))
            .clickable(role = Role.Tab, onClick = onClick)
            .semantics { contentDescription = text }
            .padding(horizontal = 16.dp, vertical = 9.dp),
    )
}
