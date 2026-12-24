package ke.co.kavangi.dannex.ui.share

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.computers.ComputerAvatar
import ke.co.kavangi.dannex.ui.computers.reachText
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.qualityText
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * The folder of this phone a file named [name] will be saved in, for [TargetList]: the one picked
 * for it alone ([picked]), else as Settings has it.
 */
@Composable
fun phoneFolder(name: String?, picked: String? = null, torrent: Boolean = false): String {
    val g = rememberGraph()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    // Whether a picked folder is still there is asked of the phone's storage: not on the screen's thread.
    val usual by produceState(stringResource(R.string.setting_folder_default), settings, name, torrent) {
        value = withContext(Dispatchers.IO) { g.downloads.storage.folderName(settings, name, torrent) }
    }
    return picked ?: usual
}

/**
 * Where to send it: this phone, or one of the paired computers, each with its picture and where
 * it stands (connected, away since…, never reached), so an away computer is chosen knowingly.
 */
@Composable
fun TargetList(
    computers: List<ComputerState>,
    selected: String,
    onSelect: (String) -> Unit,
    phoneEnabled: Boolean = true,
    phoneNote: String? = null,
    phoneFolder: String = stringResource(R.string.setting_folder_default),
    showPhone: Boolean = true,
) {
    val c = Ddm.colors
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card)
            .then(if (c.dark) Modifier else Modifier.border(0.7.dp, c.divider, RoundedCornerShape(22.dp))),
    ) {
        if (showPhone) TargetRow(
            picture = {
                Box(Modifier.size(42.dp).clip(RoundedCornerShape(14.dp)).background(c.amber.copy(alpha = if (c.dark) 0.22f else 0.16f)), contentAlignment = Alignment.Center) {
                    Icon(Icons.Rounded.PhoneAndroid, contentDescription = null, tint = if (phoneEnabled) c.amber else c.textSecondary)
                }
            },
            title = stringResource(R.string.target_phone),
            summary = phoneNote ?: stringResource(R.string.saved_in_folder, ltr(phoneFolder)),
            summaryTint = null,
            selected = selected == ShareTarget.PHONE,
            enabled = phoneEnabled,
        ) { onSelect(ShareTarget.PHONE) }
        computers.forEach { s ->
            val (status, tint) = reachText(s)
            TargetRow(
                picture = { ComputerAvatar(s, 42.dp) },
                title = s.computer.name,
                summary = status + if (s.waiting > 0) " · " + pluralStringResource(R.plurals.waiting_links, s.waiting, s.waiting) else "",
                summaryTint = tint,
                selected = selected == s.id,
                enabled = true,
            ) { onSelect(s.id) }
        }
    }
}

@Composable
private fun TargetRow(
    picture: @Composable () -> Unit,
    title: String,
    summary: String,
    summaryTint: Color?,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val c = Ddm.colors
    Row(
        Modifier
            .fillMaxWidth()
            .background(if (selected) c.accentSoft else Color.Transparent)
            .selectable(selected = selected, enabled = enabled, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        picture()
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = if (enabled) c.text else c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(summary, style = MaterialTheme.typography.bodySmall, color = summaryTint ?: c.textSecondary, maxLines = 2)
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
        is Sent.OnPhone -> Triple(
            Icons.Rounded.CheckCircle, c.good,
            stringResource(if (sent.existing) R.string.sent_phone_existing else R.string.sent_phone),
        )
        is Sent.NameTaken -> Triple(Icons.Rounded.HourglassTop, c.warn, stringResource(R.string.name_taken_title, sent.name))
        is Sent.Skipped -> Triple(Icons.Rounded.CheckCircle, c.textSecondary, stringResource(R.string.name_taken_skipped, sent.name))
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
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card).padding(18.dp)
            .semantics(mergeDescendants = true) { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Icon(
            icon, contentDescription = null, tint = tint,
            modifier = Modifier.size(30.dp).then(
                if (sent is Sent.OnPhone || sent is Sent.OnComputer) Modifier.spark(true, tint) else Modifier,
            ),
        )
        Text(text, style = MaterialTheme.typography.bodyLarge)
    }
}

/**
 * A name already in the download's folder (Settings → Saving → Same name: Ask): keep both (the
 * new one numbered), replace the old file, or skip this download.
 */
@Composable
fun NameTakenChoice(taken: Sent.NameTaken, onPick: (Duplicates) -> Unit) {
    val c = Ddm.colors
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card)
            .semantics(mergeDescendants = false) { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
    ) {
        Text(
            stringResource(R.string.name_taken_title, taken.name),
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp),
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            stringResource(R.string.name_taken_text, taken.folder),
            style = MaterialTheme.typography.bodyMedium,
            color = c.textSecondary,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 8.dp),
        )
        listOf(
            Duplicates.RENAME to R.string.name_taken_keep_both,
            Duplicates.REPLACE to R.string.name_taken_replace,
            Duplicates.SKIP to R.string.name_taken_skip,
        ).forEach { (d, label) ->
            Text(
                stringResource(label),
                style = MaterialTheme.typography.titleSmall,
                color = when (d) {
                    Duplicates.RENAME -> c.accent
                    Duplicates.REPLACE -> c.bad
                    else -> c.text
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) { onPick(d) }
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 20.dp, vertical = 14.dp),
            )
        }
    }
}