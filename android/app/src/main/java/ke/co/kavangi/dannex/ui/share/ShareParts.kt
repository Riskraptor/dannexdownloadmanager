package ke.co.kavangi.dannex.ui.share

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.HourglassTop
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.linkText
import ke.co.kavangi.dannex.ui.qualityText
import ke.co.kavangi.dannex.ui.theme.Ddm

/** Where to send it: this phone, or one of the paired computers (each with how it is reached). */
@Composable
fun TargetList(
    computers: List<ComputerState>,
    selected: String,
    onSelect: (String) -> Unit,
    phoneEnabled: Boolean = true,
    phoneNote: String? = null,
    showPhone: Boolean = true,
) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(Ddm.colors.card)) {
        if (showPhone) TargetRow(
            icon = Icons.Rounded.PhoneAndroid,
            title = stringResource(R.string.target_phone),
            summary = phoneNote ?: stringResource(R.string.target_phone_summary),
            selected = selected == ShareTarget.PHONE,
            enabled = phoneEnabled,
            dot = null,
        ) { onSelect(ShareTarget.PHONE) }
        computers.forEach { s ->
            TargetRow(
                icon = Icons.Rounded.Computer,
                title = s.computer.name,
                summary = linkText(s) + if (s.waiting > 0) " · " + pluralStringResource(R.plurals.waiting_links, s.waiting, s.waiting) else "",
                selected = selected == s.id,
                enabled = true,
                dot = when (s.link) {
                    Link.CONNECTED -> Ddm.colors.good
                    Link.CONNECTING, Link.LOOKING -> Ddm.colors.warn
                    Link.OFFLINE -> Ddm.colors.textSecondary
                },
            ) { onSelect(s.id) }
        }
    }
}

@Composable
private fun TargetRow(
    icon: ImageVector,
    title: String,
    summary: String,
    selected: Boolean,
    enabled: Boolean,
    dot: Color?,
    onClick: () -> Unit,
) {
    val c = Ddm.colors
    Row(
        Modifier
            .fillMaxWidth()
            .selectable(selected = selected, enabled = enabled, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(c.accentSoft), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = if (enabled) c.accent else c.textSecondary)
            if (dot != null) {
                Box(Modifier.align(Alignment.BottomEnd).size(12.dp).clip(CircleShape).background(c.card).padding(2.dp)) {
                    Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
                }
            }
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = if (enabled) c.text else c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(summary, style = MaterialTheme.typography.bodySmall, maxLines = 2)
        }
        RadioButton(
            selected = selected,
            onClick = null,
            enabled = enabled,
            colors = RadioButtonDefaults.colors(selectedColor = c.accent, unselectedColor = c.textSecondary),
        )
    }
}

/** A video page's quality, as DDM's own page asks it. */
@Composable
fun QualityList(always: Boolean, onAlways: (Boolean) -> Unit, onPick: (VideoQuality) -> Unit) {
    val c = Ddm.colors
    Column(Modifier.fillMaxWidth()) {
        Text(
            stringResource(R.string.quality_question),
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 6.dp),
        )
        Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card)) {
            VideoQuality.entries.filter { it != VideoQuality.ASK }.forEach { q ->
                Text(
                    qualityText(q),
                    style = MaterialTheme.typography.titleSmall,
                    color = if (q == VideoQuality.BEST) c.accent else c.text,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(role = Role.Button) { onPick(q) }
                        .padding(horizontal = 20.dp, vertical = 15.dp),
                )
            }
        }
        Row(
            Modifier.fillMaxWidth().clickable { onAlways(!always) }.padding(horizontal = 16.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(
                checked = always,
                onCheckedChange = onAlways,
                colors = CheckboxDefaults.colors(checkedColor = c.accent, checkmarkColor = c.onAccent),
            )
            Text(stringResource(R.string.quality_always), style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** How sending went, with its icon. */
@Composable
fun SentCard(sent: Sent) {
    val c = Ddm.colors
    val (icon, tint, text) = when (sent) {
        is Sent.OnPhone -> Triple(Icons.Rounded.CheckCircle, c.good, stringResource(R.string.sent_phone))
        is Sent.OnComputer -> Triple(
            Icons.Rounded.CheckCircle,
            c.good,
            if (sent.pending) stringResource(R.string.sent_computer_torrent, sent.name) else stringResource(R.string.sent_computer, sent.name),
        )
        is Sent.Waiting -> Triple(Icons.Rounded.HourglassTop, c.warn, stringResource(R.string.sent_waiting, sent.name))
        is Sent.Failed -> Triple(Icons.Rounded.ErrorOutline, c.bad, failureText(sent.failure))
        Sent.NeedsQuality -> Triple(Icons.Rounded.HourglassTop, c.accent, "")
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card).padding(18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(30.dp))
        Text(text, style = MaterialTheme.typography.bodyLarge)
    }
}
