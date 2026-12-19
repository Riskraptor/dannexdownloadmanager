package ke.co.kavangi.dannex.ui.video

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.RangeSlider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlin.math.roundToLong

/** The sound's language, subtitles, only a part: closed, what each is set to said in its row. */
@Composable
internal fun MoreChoices(p: Pick) {
    val offer = p.offer
    val parts = p.length > 2_000 && !p.video.live
    if (offer.languages.isEmpty() && offer.subtitles.isEmpty() && !parts) return
    SectionHeader(text(R.string.video_more))
    Card {
        if (offer.languages.isNotEmpty()) {
            val now = p.language ?: offer.languages.first().code
            Fold(text(R.string.video_language), languageName(now), "language") {
                offer.languages.forEach { l ->
                    val name = languageName(l.code)
                    Choose(if (l.original) stringResource(R.string.video_language_original, name) else name, l.code == now) { p.speak(l.code) }
                }
            }
            if (offer.subtitles.isNotEmpty() || parts) Divider()
        }
        if (offer.subtitles.isNotEmpty()) {
            val on = offer.subtitles.filter { it.key in p.subtitles }.map { subtitleName(it) }
            Fold(text(R.string.video_subtitles), if (on.isEmpty()) text(R.string.video_subtitles_none) else on.joinToString(", "), "subtitles") {
                Text(text(R.string.video_subtitles_note), style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp))
                offer.subtitles.forEach { s -> Tick(subtitleName(s), s.key in p.subtitles) { p.subtitle(s.key, it) } }
            }
            if (parts) Divider()
        }
        if (parts) {
            val summary = if (!p.part) text(R.string.video_part_all) else stringResource(R.string.video_part_of, ltr(Units.clock(p.from)), ltr(Units.clock(if (p.to > 0) p.to else p.length)))
            Fold(text(R.string.video_part), summary, "part") { PartPicker(p) }
        }
    }
}

/** From and to: by a chapter, by hand along the video, or typed. */
@Composable
private fun PartPicker(p: Pick) {
    val k = Ddm.colors
    val to = if (p.to > 0) p.to else p.length
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
        val from = stringResource(R.string.video_part_from)
        val until = stringResource(R.string.video_part_to)
        RangeSlider(
            value = p.from.toFloat()..to.toFloat(),
            onValueChange = { r -> p.part((r.start / 1000f).roundToLong() * 1000, (r.endInclusive / 1000f).roundToLong() * 1000) },
            valueRange = 0f..p.length.toFloat(),
            colors = SliderDefaults.colors(thumbColor = k.accent, activeTrackColor = k.accent, inactiveTrackColor = k.track),
            modifier = Modifier.semantics { contentDescription = "$from, $until" },
        )
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            TimeField(from, p.from, Modifier.weight(1f)) { p.part(it, p.to) }
            TimeField(until, to, Modifier.weight(1f)) { p.part(p.from, it) }
        }
        val chapters = p.video.chapters.filter { it.to > it.from }.take(60)
        if (chapters.isNotEmpty()) {
            Text(text(R.string.video_chapters), style = MaterialTheme.typography.labelMedium, color = k.textSecondary, modifier = Modifier.padding(top = 12.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                chapters.forEach { c ->
                    val a = (c.from * 1000).toLong()
                    val b = (c.to * 1000).toLong()
                    FilterChip(c.title.take(40), p.part && p.from == a && (p.to == b || b >= p.length && p.to == 0L)) { p.part(a, b) }
                }
            }
        }
        if (p.part) {
            Text(
                text(R.string.video_part_clear), style = MaterialTheme.typography.labelLarge, color = k.accent,
                modifier = Modifier.clip(RoundedCornerShape(20.dp)).clickable(role = Role.Button) { p.part(0, 0) }.padding(horizontal = 8.dp, vertical = 14.dp),
            )
        }
        Spacer(Modifier.height(10.dp))
    }
}

/** A time typed with digits alone ([PartTimes]); taken when the field is left or Done is pressed. */
@Composable
private fun TimeField(label: String, ms: Long, modifier: Modifier, onTime: (Long) -> Unit) {
    val k = Ddm.colors
    var typed by remember { mutableStateOf<TextFieldValue?>(null) }
    fun take() {
        typed?.let { t -> PartTimes.ms(t.text)?.let(onTime) }
        typed = null
    }
    OutlinedTextField(
        value = typed ?: TextFieldValue(PartTimes.of(ms)),
        onValueChange = { v -> if (v.text != (typed?.text ?: PartTimes.of(ms))) typed = PartTimes.shown(v.text).let { TextFieldValue(it, TextRange(it.length)) } },
        label = { Text(label) }, singleLine = true, shape = MaterialTheme.shapes.medium, textStyle = MaterialTheme.typography.titleMedium.copy(fontFeatureSettings = "tnum"),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = {
            take()
            defaultKeyboardAction(ImeAction.Done)
        }),
        colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = k.accent, unfocusedBorderColor = k.divider, cursorColor = k.accent, focusedLabelColor = k.accent),
        modifier = modifier.onFocusChanged { if (!it.isFocused) take() },
    )
}

/** A row that opens what it names, under it; closed, it says what is set. */
@Composable
internal fun Fold(title: String, summary: String, tag: String, content: @Composable ColumnScope.() -> Unit) {
    var open by rememberSaveable(tag) { mutableStateOf(false) }
    val on = stringResource(R.string.video_fold_open)
    val off = stringResource(R.string.video_fold_closed)
    OneRow(
        title = title, summary = summary, summaryAccent = true, modifier = Modifier.semantics { stateDescription = if (open) on else off }.testTag("fold-$tag"),
        trailing = { Icon(Icons.Rounded.ExpandMore, contentDescription = null, tint = Ddm.colors.textSecondary, modifier = Modifier.rotate(if (open) 180f else 0f)) },
        onClick = { open = !open },
    )
    AnimatedVisibility(open, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) { Column(Modifier.fillMaxWidth(), content = content) }
}

@Composable
private fun Choose(name: String, chosen: Boolean, onClick: () -> Unit) {
    val k = Ddm.colors
    Row(Modifier.fillMaxWidth().selectable(chosen, role = Role.RadioButton, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        RadioButton(chosen, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = k.accent, unselectedColor = k.textSecondary))
    }
}

@Composable
private fun Tick(name: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val k = Ddm.colors
    Row(Modifier.fillMaxWidth().toggleable(on, role = Role.Checkbox, onValueChange = onChange).heightIn(min = 48.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Checkbox(on, onCheckedChange = null, colors = CheckboxDefaults.colors(checkedColor = k.accent, checkmarkColor = k.onAccent))
    }
}
