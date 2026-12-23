package ke.co.kavangi.dannex.ui.video

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.os.ConfigurationCompat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.LastChoice
import ke.co.kavangi.dannex.video.ListEntry
import ke.co.kavangi.dannex.video.Wanted

/** A playlist or a channel: its videos to tick, one quality for all. */
@Composable
internal fun ColumnScope.ListPart(chooser: VideoChooser, l: ListPick, queueRow: (@Composable () -> Unit)?, onSave: (() -> Unit) -> Unit) {
    val k = Ddm.colors
    val fmt = rememberFormats()
    BackLine(chooser)
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
        Text(l.list.title, style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
        val here = fmt.count(l.entries.size.toLong())
        val count = when {
            l.lists -> null
            l.list.total > l.entries.size && l.more -> stringResource(R.string.video_list_first, here, fmt.count(l.list.total.toLong()))
            else -> pluralStringResource(R.plurals.video_count, l.entries.size, here)
        }
        Text(listOfNotNull(l.list.author, count).joinToString(" · "), style = Ddm.figures, color = k.textSecondary)
    }
    Spacer(Modifier.height(8.dp))
    if (!l.lists) {
        if (l.entries.size > 8) SearchField(l)
        Chips {
            FilterChip(text(R.string.video_all), l.allTicked) { l.tickAll() }
            if (l.more && l.query.isBlank()) {
                val all = if (l.list.total > 0) stringResource(R.string.video_all_of, fmt.count(l.list.total.toLong())) else text(R.string.video_all_whole)
                FilterChip(all, false) { chooser.more(l, whole = true) }
            }
            FilterChip(text(R.string.video_numbered), l.numbered) { l.numbered = !l.numbered }
        }
    }
    val shown = l.shown
    LazyColumn(Modifier.fillMaxWidth().weight(1f, fill = false).testTag("video-list")) {
        items(shown, key = { "${it.index} ${it.url}" }) { e -> EntryRow(chooser, l, e) }
        if (shown.isEmpty() && !l.more) {
            item(key = "none") { Text(text(R.string.video_nothing_like_it), style = MaterialTheme.typography.bodyMedium, color = k.textSecondary, modifier = Modifier.padding(24.dp)) }
        }
        if (l.more) {
            item(key = "more") {
                if (l.query.isBlank() || l.loading) {
                    // Its end is in sight: what follows is asked for.
                    if (l.query.isBlank()) LaunchedEffect(l.entries.size) { chooser.more(l) }
                    Column { repeat(2) { SkeletonRow(bar = false) } }
                } else {
                    SoftButton(text(R.string.video_search_on), Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp)) { chooser.more(l) }
                }
            }
        }
    }
    if (l.lists) return
    Spacer(Modifier.height(6.dp))
    ForAll(l)
    queueRow?.let {
        Card { it() }
        Spacer(Modifier.height(8.dp))
    }
    if (chooser.saving) Box(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp)) { CometProgress(null, Flow.RUNNING, height = 4.dp) }
    val n = l.chosen.size
    PillButton(
        if (n == 0) text(R.string.video_tick_some) else pluralStringResource(R.plurals.video_download_count, n, n), Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("video-go"),
        enabled = n > 0 && !chooser.saving, icon = Icons.Rounded.Download,
    ) { onSave { chooser.save(l) } }
}

@Composable
private fun Chips(content: @Composable () -> Unit) = Row(
    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
) { content() }

@Composable
private fun SearchField(l: ListPick) {
    val k = Ddm.colors
    OutlinedTextField(
        value = l.query, onValueChange = { l.query = it }, singleLine = true, shape = MaterialTheme.shapes.medium, placeholder = { Text(text(R.string.video_search_list)) },
        leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null, tint = k.textSecondary) },
        trailingIcon = if (l.query.isEmpty()) null else ({ ActionIcon(Icons.Rounded.Close, text(R.string.action_clear_search)) { l.query = "" } }),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("video-search"),
        colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = k.accent, unfocusedBorderColor = k.divider, cursorColor = k.accent),
    )
}

@Composable
private fun EntryRow(chooser: VideoChooser, l: ListPick, e: ListEntry) {
    val k = Ddm.colors
    val on = e.url in l.ticked
    val can = l.can(e)
    val tap = if (e.list) Modifier.clickable(role = Role.Button) { chooser.open(e.url, e.title) } else Modifier.toggleable(on, enabled = can, role = Role.Checkbox) { l.tick(e) }
    Row(
        Modifier.fillMaxWidth().background(if (on) k.accentSoft else Color.Transparent).then(tap).heightIn(min = 64.dp).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (!e.list) {
            Picture(e.picture, 112.dp, Modifier.width(96.dp).height(54.dp), corner = 10.dp) { if (e.seconds > 0) OnPicture(Units.clock((e.seconds * 1000).toLong())) }
            Spacer(Modifier.width(14.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(e.title, style = MaterialTheme.typography.titleSmall, color = if (can || e.list) k.text else k.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (e.unavailable) {
                Text(text(R.string.video_unavailable), style = MaterialTheme.typography.bodySmall)
            } else if (l.has(e)) {
                Text(
                    text(R.string.video_already), style = MaterialTheme.typography.labelSmall, color = k.good,
                    modifier = Modifier.clip(RoundedCornerShape(7.dp)).background(k.good.copy(alpha = 0.14f)).padding(horizontal = 7.dp, vertical = 2.dp),
                )
            }
        }
        Spacer(Modifier.width(10.dp))
        if (e.list) Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = k.textSecondary)
        else Checkbox(on, onCheckedChange = null, enabled = can, colors = CheckboxDefaults.colors(checkedColor = k.accent, checkmarkColor = k.onAccent))
    }
}

/** One quality for all of them (where a video has less, its best), and their subtitles. */
@Composable
private fun ForAll(l: ListPick) {
    val q = l.quality
    val video = q.kind == Wanted.VIDEO
    Chips {
        FilterChip(text(R.string.quality_best), video && q.lines == 0) { l.quality = LastChoice(Wanted.VIDEO, 0, subtitles = q.subtitles) }
        listOf(1080, 720, 480, 360).forEach { n -> FilterChip(ltr("${n}p"), video && q.lines == n) { l.quality = LastChoice(Wanted.VIDEO, n, subtitles = q.subtitles) } }
        FilterChip(text(R.string.video_sound_only), !video) { l.quality = LastChoice(Wanted.SOUND, subtitles = q.subtitles) }
    }
    val phone = ConfigurationCompat.getLocales(LocalConfiguration.current)[0]?.language.orEmpty()
    // The phone's language and English, and what was taken the last time.
    val languages = remember(phone) { (listOf(phone, "en") + q.subtitles.map { it.removePrefix("auto:") }).filter { it.isNotBlank() }.distinct() }
    Chips {
        Text(text(R.string.video_subtitles), style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
        languages.forEach { code ->
            val on = q.subtitles.any { it.removePrefix("auto:") == code }
            FilterChip(languageName(code), on) { l.quality = q.copy(subtitles = if (on) q.subtitles.filter { it.removePrefix("auto:") != code } else q.subtitles + code) }
        }
    }
    Spacer(Modifier.height(8.dp))
}
