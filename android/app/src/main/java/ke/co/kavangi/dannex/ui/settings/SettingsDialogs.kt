package ke.co.kavangi.dannex.ui.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDefaults
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.queues.dayLetters
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.text.DateFormatSymbols
import java.util.Calendar

/** The dialog a setting asked for ([Env.ask]), until it is answered or dismissed. */
@Composable
fun AskHost(env: Env, ask: Ask?, dismiss: () -> Unit) {
    when (ask) {
        null -> Unit
        is Ask.Pick<*> -> PickDialog(ask, dismiss)
        is Ask.Steps -> StepDialog(ask, dismiss)
        is Ask.Window -> WindowDialog(ask, dismiss)
        is Ask.Many -> ManyDialog(ask, dismiss)
        is Ask.Text -> TextDialog(ask, dismiss)
        is Ask.Confirm -> OneDialog(
            onDismiss = dismiss,
            title = ask.title,
            text = ask.text,
            buttons = listOf(
                DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
                DialogButton(ask.action, destructive = ask.destructive) {
                    dismiss()
                    ask.onConfirm()
                },
            ),
        )
        is Ask.Info -> OneDialog(onDismiss = dismiss, title = ask.title, text = ask.text, buttons = listOf(DialogButton(stringResource(R.string.action_ok), onClick = dismiss)))
        is Ask.Folder -> FolderDialog(env, ask, dismiss)
    }
}

@Composable
private fun <T> PickDialog(ask: Ask.Pick<T>, dismiss: () -> Unit) =
    Choice(ask.title, ask.options, ask.selected, note = ask.note, onDismiss = dismiss, onPick = ask.onPick)

/** One of a few choices, each a radio row; picking one closes it. */
@Composable
fun <T> Choice(title: String, options: List<Pair<T, String>>, selected: T, onDismiss: () -> Unit, note: String? = null, onPick: (T) -> Unit) {
    val haptics = LocalHapticFeedback.current
    OneDialog(onDismiss = onDismiss, title = title, text = note, buttons = listOf(DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss))) {
        options.forEach { (value, label) ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp)).selectable(selected = value == selected, role = Role.RadioButton) {
                    haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                    onPick(value)
                    onDismiss()
                },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(
                    selected = value == selected,
                    onClick = null,
                    colors = RadioButtonDefaults.colors(selectedColor = Ddm.colors.accent),
                    modifier = Modifier.padding(12.dp),
                )
                Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(end = 8.dp))
            }
        }
    }
}

/** A value on a scale of steps (connections, a limit, a ratio): the value large, a slider under it. */
@Composable
internal fun StepDialog(ask: Ask.Steps, dismiss: () -> Unit) {
    val haptics = LocalHapticFeedback.current
    val start = ask.values.indexOfFirst { it >= ask.current }.let { if (it < 0) ask.values.lastIndex else it }
    var v by remember(ask) { mutableFloatStateOf(start.toFloat()) }
    val i = v.toInt().coerceIn(0, ask.values.lastIndex)
    OneDialog(
        onDismiss = dismiss,
        title = ask.title,
        text = ask.note,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.action_save)) {
                ask.onSet(ask.values[i])
                dismiss()
            },
        ),
    ) {
        Text(
            ask.label(ask.values[i]),
            style = MaterialTheme.typography.headlineSmall.copy(fontFeatureSettings = "tnum"),
            color = Ddm.colors.accent,
            modifier = Modifier.padding(vertical = 8.dp),
        )
        Slider(
            value = v,
            onValueChange = {
                if (it.toInt() != v.toInt()) haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
                v = it
            },
            valueRange = 0f..ask.values.lastIndex.toFloat().coerceAtLeast(1f),
            steps = (ask.values.size - 2).coerceAtLeast(0),
            colors = SliderDefaults.colors(thumbColor = Ddm.colors.accent, activeTrackColor = Ddm.colors.accent, inactiveTrackColor = Ddm.colors.track),
            modifier = Modifier.semantics { contentDescription = ask.title },
        )
    }
}

/** Hours (from, until: overnight when until comes first) and the days of the week they hold on. */
@Composable
private fun WindowDialog(ask: Ask.Window, dismiss: () -> Unit) {
    val fmt = rememberFormats()
    var start by remember { mutableIntStateOf(ask.start) }
    var end by remember { mutableIntStateOf(ask.end) }
    var days by remember { mutableIntStateOf(ask.days) }
    var picking by remember { mutableStateOf<Int?>(null) }
    OneDialog(
        onDismiss = dismiss,
        title = ask.title,
        text = ask.note,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.action_save)) {
                ask.onSave(start, end, if (days == 0) Days.ALL else days)
                dismiss()
            },
        ),
    ) {
        Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            TimeField(stringResource(R.string.schedule_from), fmt.timeOfDay(start), Modifier.weight(1f)) { picking = 0 }
            TimeField(stringResource(R.string.schedule_to), fmt.timeOfDay(end), Modifier.weight(1f)) { picking = 1 }
        }
        if (end < start) {
            Text(stringResource(R.string.window_overnight), style = MaterialTheme.typography.bodySmall, color = Ddm.colors.textSecondary, modifier = Modifier.padding(top = 6.dp))
        }
        Text(stringResource(R.string.window_days), style = MaterialTheme.typography.titleSmall, color = Ddm.colors.textSecondary, modifier = Modifier.padding(top = 16.dp, bottom = 8.dp))
        DayPicker(days) { days = it }
        Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(stringResource(R.string.days_every), days == Days.ALL) { days = Days.ALL }
            FilterChip(stringResource(R.string.days_weekdays), days == Days.WEEKDAYS) { days = Days.WEEKDAYS }
            FilterChip(stringResource(R.string.days_weekend), days == Days.WEEKEND) { days = Days.WEEKEND }
        }
    }
    picking?.let { which ->
        TimeDialog(
            title = stringResource(if (which == 0) R.string.schedule_from else R.string.schedule_to),
            minute = if (which == 0) start else end,
            onDismiss = { picking = null },
        ) { m -> if (which == 0) start = m else end = m }
    }
}

@Composable
internal fun TimeField(label: String, value: String, modifier: Modifier, onClick: () -> Unit) {
    val c = Ddm.colors
    androidx.compose.foundation.layout.Column(
        modifier.clip(RoundedCornerShape(16.dp)).background(c.accentSoft)
            .selectable(selected = false, role = Role.Button, onClick = onClick)
            .heightIn(min = 64.dp).padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = c.textSecondary)
        Text(value, style = MaterialTheme.typography.headlineSmall.copy(fontFeatureSettings = "tnum"), color = c.accent)
    }
}

/** The week's seven days as round toggles, Monday (or the phone's first day) first. */
@Composable
fun DayPicker(days: Int, onChange: (Int) -> Unit) {
    val c = Ddm.colors
    val haptics = LocalHapticFeedback.current
    val locale = phoneLocale()
    val order = remember(locale) { weekOrder(Calendar.getInstance(locale).firstDayOfWeek) }
    // Whole words as short names (Arabic) would be cut to the same letters: their own initials then.
    val short = remember(locale) {
        val names = DateFormatSymbols.getInstance(locale).shortWeekdays.toList()
        if (names.any { it.length > 5 }) dayLetters(locale).let { l -> List(8) { if (it == 0) "" else l[Days.iso(it)] } } else names
    }
    val long = remember(locale) { DateFormatSymbols.getInstance(locale).weekdays }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        order.forEach { iso ->
            val on = Days.has(days, iso)
            val bg by animateColorAsState(if (on) c.accent else c.card, label = "day")
            val fg by animateColorAsState(if (on) c.onAccent else c.text, label = "day-text")
            val calDay = (iso + 1) % 7 + 1
            Box(
                Modifier.weight(1f).heightIn(min = 48.dp).clip(CircleShape).background(bg)
                    .then(if (on) Modifier else Modifier.border(0.7.dp, c.divider, CircleShape))
                    .toggleable(value = on, role = Role.Checkbox) {
                        haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                        // At least one day stays chosen.
                        (days xor (1 shl iso)).takeIf { it != 0 }?.let(onChange)
                    }
                    .semantics { contentDescription = long[calDay] },
                contentAlignment = Alignment.Center,
            ) {
                Text(short[calDay].take(3), style = MaterialTheme.typography.labelMedium, color = fg, textAlign = TextAlign.Center, maxLines = 1)
            }
        }
    }
}

/** ISO days (Monday 0) in the order a week is shown, starting at [firstCalendarDay]. */
internal fun weekOrder(firstCalendarDay: Int): List<Int> {
    val first = Days.iso(firstCalendarDay)
    return (0 until 7).map { (first + it) % 7 }
}

@Composable
private fun ManyDialog(ask: Ask.Many, dismiss: () -> Unit) {
    var chosen by remember(ask) { mutableStateOf(ask.selected) }
    OneDialog(
        onDismiss = dismiss,
        title = ask.title,
        text = ask.note,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.action_save)) {
                ask.onSet(chosen)
                dismiss()
            },
        ),
    ) {
        ask.options.forEach { (value, label) ->
            val on = value in chosen
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp))
                    .toggleable(value = on, role = Role.Checkbox) { chosen = if (on) chosen - value else chosen + value },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(
                    checked = on,
                    onCheckedChange = null,
                    colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                    modifier = Modifier.padding(12.dp),
                )
                Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(end = 8.dp))
            }
        }
    }
}

@Composable
internal fun TextDialog(ask: Ask.Text, dismiss: () -> Unit) {
    var text by remember(ask) { mutableStateOf(ask.value) }
    val error = ask.check(text)
    val c = Ddm.colors
    OneDialog(
        onDismiss = dismiss,
        title = ask.title,
        text = ask.note,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.action_save)) {
                if (ask.check(text) == null) {
                    ask.onSet(text.trim())
                    dismiss()
                }
            },
        ),
    ) {
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            singleLine = true,
            placeholder = { Text(ask.hint) },
            isError = error != null,
            supportingText = { if (error != null) Text(error) },
            keyboardOptions = KeyboardOptions(keyboardType = if (ask.number) KeyboardType.Number else KeyboardType.Text),
            colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = c.accent, cursorColor = c.accent, focusedLabelColor = c.accent),
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        )
    }
}

/** Where a kind of file goes: back to the default, a folder picked, or straight to the memory card. */
@Composable
private fun FolderDialog(env: Env, ask: Ask.Folder, dismiss: () -> Unit) {
    val context = LocalContext.current
    val card = remember { memoryCard(context) }
    OneDialog(
        onDismiss = dismiss,
        title = ask.title,
        text = ask.note ?: stringResource(R.string.folder_choose_text),
        buttons = listOf(
            DialogButton(ask.defaultLabel) {
                dismiss()
                env.launch {
                    when (ask.which) {
                        Folders.DOWNLOADS -> env.g.settings.setFolder("", "")
                        Folders.RECEIVED -> env.g.settings.setReceived("", "")
                        Folders.TORRENTS -> env.g.settings.update { it.copy(torrentUri = "", torrentLabel = "") }
                        else -> env.g.settings.setKindFolder(ask.which, "", "")
                    }
                }
            },
            DialogButton(stringResource(R.string.folder_pick)) {
                dismiss()
                env.pickFolder(ask.which, null)
            },
        ) + listOfNotNull(
            // Torrents can't go to a memory card's folder (they need a path for each file).
            card?.takeIf { ask.which != Folders.TORRENTS }?.let { (name, root) ->
                DialogButton(name) {
                    dismiss()
                    env.pickFolder(ask.which, root)
                }
            },
        ),
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TimeDialog(title: String, minute: Int, onDismiss: () -> Unit, onPick: (Int) -> Unit) {
    val context = LocalContext.current
    val state = rememberTimePickerState(minute / 60, minute % 60, android.text.format.DateFormat.is24HourFormat(context))
    OneDialog(
        onDismiss = onDismiss,
        title = title,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss),
            DialogButton(stringResource(R.string.action_save)) {
                onPick(state.hour * 60 + state.minute)
                onDismiss()
            },
        ),
    ) {
        val c = Ddm.colors
        TimePicker(
            state = state,
            modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
            colors = TimePickerDefaults.colors(
                clockDialSelectedContentColor = c.onAccent,
                selectorColor = c.accent,
                timeSelectorSelectedContainerColor = c.accentSoft,
                timeSelectorSelectedContentColor = c.accent,
                periodSelectorSelectedContainerColor = c.accentSoft,
                periodSelectorSelectedContentColor = c.accent,
                clockDialColor = c.card,
                timeSelectorUnselectedContainerColor = c.card,
            ),
        )
    }
}

/** The phone's memory card when one is in (its name, and its root for the picker), or null. */
internal fun memoryCard(context: android.content.Context): Pair<String, android.net.Uri?>? {
    if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.N) return null
    val sm = context.getSystemService(android.os.storage.StorageManager::class.java) ?: return null
    val v = sm.storageVolumes.firstOrNull { it.isRemovable && it.state == android.os.Environment.MEDIA_MOUNTED } ?: return null
    val uuid = v.uuid ?: return null
    val root = android.provider.DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "$uuid:")
    return v.getDescription(context) to root
}
