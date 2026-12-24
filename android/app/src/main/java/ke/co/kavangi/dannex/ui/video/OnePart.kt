package ke.co.kavangi.dannex.ui.video

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FiberManualRecord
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.share.TargetList
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.Choice
import java.util.Locale

/** One video: what it is, and everything it can be saved as, the usual ready under the thumb. */
@Composable
internal fun ColumnScope.OnePart(chooser: VideoChooser, p: Pick, computers: List<ComputerState>, away: Away, queueRow: (@Composable () -> Unit)?, onSave: (() -> Unit) -> Unit) {
    val fmt = rememberFormats()
    val computer = computers.firstOrNull { it.id == away.target }
    Scrolling {
        BackLine(chooser)
        VideoHead(p)
        chooser.around?.let { list ->
            Card { NavRow(text(R.string.video_whole_list), leading = { Icon(Icons.AutoMirrored.Rounded.PlaylistPlay, contentDescription = null, tint = Ddm.colors.accent) }) { chooser.open(list) } }
        }
        if (computers.isNotEmpty()) {
            Card {
                Fold(text(R.string.add_where), computer?.computer?.name ?: text(R.string.target_phone), "where") {
                    TargetList(computers, away.target, onSelect = { away.target = it }, phoneNote = text(R.string.video_phone_note))
                    Spacer(Modifier.height(10.dp))
                }
            }
        }
        if (p.offer.videos.isNotEmpty()) {
            SectionHeader(text(R.string.video_quality))
            Card { p.offer.videos.forEachIndexed { i, c -> ChoiceRow(c, p, fmt, last = i == p.offer.videos.lastIndex) } }
        }
        if (p.offer.sounds.isNotEmpty()) {
            SectionHeader(text(R.string.video_sound_only))
            Card { p.offer.sounds.forEachIndexed { i, c -> ChoiceRow(c, p, fmt, last = i == p.offer.sounds.lastIndex) } }
        }
        // A computer takes the quality; its own settings say the rest.
        if (computer == null) {
            MoreChoices(p)
            queueRow?.let { Card { it() } }
        }
    }
    Spacer(Modifier.height(10.dp))
    val c = p.choice
    val label = when {
        c == null -> text(R.string.action_download)
        p.video.live -> text(R.string.video_record)
        // A size kept on one line ("218 MB", never "MB" alone under it when the words are large).
        else -> listOfNotNull(text(R.string.action_download), qualityName(c), sizeText(fmt, p.size, c.about || p.part)?.replace(' ', '\u00a0').takeIf { computer == null }).joinToString(" · ")
    }
    PillButton(
        label, Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("video-go"), enabled = c != null && !chooser.saving && !away.busy,
        icon = if (p.video.live) Icons.Rounded.FiberManualRecord else Icons.Rounded.Download,
    ) {
        if (computer != null) away.send(computer.id, Away.quality(c), p.video.page, p.video.title) else onSave { chooser.save(p) }
    }
}

/** The video itself: its picture with its length, its title, whose it is. */
@Composable
private fun VideoHead(p: Pick) {
    val v = p.video
    val live = stringResource(R.string.video_live)
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
        // As wide as the sheet on a phone held upright, never so tall that the choices are out of sight.
        Picture(v.picture, 480.dp, Modifier.align(Alignment.CenterHorizontally).widthIn(max = 360.dp).fillMaxWidth().aspectRatio(16f / 9f), corner = 20.dp, sound = p.offer.videos.isEmpty()) {
            if (v.live) OnPicture(live, live = true) else if (p.length > 0) OnPicture(Units.clock(p.length))
        }
        Spacer(Modifier.height(12.dp))
        Text(v.title, style = MaterialTheme.typography.titleMedium, maxLines = 3, overflow = TextOverflow.Ellipsis)
        Text(listOfNotNull(v.author, v.site.takeIf { it != v.author }).joinToString(" · "), style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (v.live) Text(stringResource(R.string.video_live_text), style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(top = 6.dp))
        Spacer(Modifier.height(10.dp))
    }
}

@Composable
private fun ChoiceRow(c: Choice, p: Pick, fmt: Formats, last: Boolean) {
    val k = Ddm.colors
    val chosen = p.choice?.let { it.key == c.key && it.main.id == c.main.id } == true
    val can = c.trouble == null
    val size = if (chosen && p.part) p.size else c.size
    Row(
        Modifier.fillMaxWidth().background(if (chosen) k.accentSoft else Color.Transparent)
            .selectable(chosen, enabled = can, role = Role.RadioButton) { p.choice = c }
            .heightIn(min = 60.dp).padding(start = 20.dp, end = 14.dp, top = 10.dp, bottom = 10.dp).testTag("choice-${c.key}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val name = if (c.video) qualityName(c) else ltr(c.ext.uppercase(Locale.ROOT))
                Text(name, style = MaterialTheme.typography.titleMedium, color = if (can) k.text else k.textSecondary)
                if (c.fps > 31) Tag(ltr("${c.fps} fps"))
                if (c.hdr) Tag("HDR")
            }
            Text(
                when {
                    !can -> text(R.string.video_cant_join)
                    p.video.live -> listOf(ltr(c.ext.uppercase(Locale.ROOT)), c.codec.label).filter { it.isNotEmpty() }.joinToString(" · ")
                    else -> madeOf(c, fmt, size, c.about || (chosen && p.part))
                },
                style = Ddm.figures, color = k.textSecondary,
            )
            if (can && !c.plays) Text(text(R.string.video_may_not_play), style = MaterialTheme.typography.bodySmall, color = k.warn)
        }
        RadioButton(chosen, onClick = null, enabled = can, colors = RadioButtonDefaults.colors(selectedColor = k.accent, unselectedColor = k.textSecondary))
    }
    if (!last) Divider()
}

@Composable
private fun Tag(text: String) {
    val k = Ddm.colors
    Text(text, style = MaterialTheme.typography.labelSmall, color = k.accent, modifier = Modifier.clip(RoundedCornerShape(7.dp)).background(k.accentSoft).padding(horizontal = 7.dp, vertical = 2.dp))
}

/** A post of several videos: each ticked, each in its usual quality. */
@Composable
internal fun ColumnScope.PostPart(chooser: VideoChooser, post: Show.Post, queueRow: (@Composable () -> Unit)?, onSave: (() -> Unit) -> Unit) {
    val fmt = rememberFormats()
    val chosen = post.picks.filter { it.ticked && it.choice != null }
    Scrolling {
        BackLine(chooser)
        Text(post.title, style = MaterialTheme.typography.titleLarge, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 24.dp))
        Text(post.site, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 2.dp, bottom = 8.dp))
        Card {
            post.picks.forEachIndexed { i, p ->
                PostRow(p, i + 1, fmt)
                if (i < post.picks.lastIndex) Divider()
            }
        }
        queueRow?.let { Card { it() } }
    }
    Spacer(Modifier.height(10.dp))
    PillButton(
        pluralStringResource(R.plurals.video_download_count, chosen.size, chosen.size), Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("video-go"),
        enabled = chosen.isNotEmpty() && !chooser.saving, icon = Icons.Rounded.Download,
    ) { onSave { chooser.save(chosen) } }
}

@Composable
private fun PostRow(p: Pick, number: Int, fmt: Formats) {
    val c = p.choice
    val on = p.ticked && c != null
    Row(
        Modifier.fillMaxWidth().toggleable(on, enabled = c != null, role = Role.Checkbox) { p.ticked = it }.heightIn(min = 64.dp).padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Picture(p.video.picture, 112.dp, Modifier.width(96.dp).height(56.dp), corner = 10.dp) { if (p.length > 0) OnPicture(Units.clock(p.length)) }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.video_number, number), style = MaterialTheme.typography.titleSmall)
            Text(if (c == null) text(R.string.video_cant_join) else qualityName(c) + " · " + madeOf(c, fmt), style = Ddm.figures, color = Ddm.colors.textSecondary)
        }
        Checkbox(on, onCheckedChange = null, enabled = c != null, colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent))
    }
}
