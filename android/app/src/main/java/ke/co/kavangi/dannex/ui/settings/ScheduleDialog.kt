package ke.co.kavangi.dannex.ui.settings

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDefaults
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm

/** Settings → Schedule: the hours downloads on the phone may run, or any time. */
@Composable
fun ScheduleDialog(s: Settings, onDismiss: () -> Unit, onSave: (on: Boolean, start: Int, end: Int) -> Unit) {
    val fmt = rememberFormats()
    var on by remember { mutableStateOf(s.scheduleOn) }
    var start by remember { mutableIntStateOf(s.scheduleStart) }
    var end by remember { mutableIntStateOf(s.scheduleEnd) }
    var picking by remember { mutableStateOf<Int?>(null) }

    OneDialog(
        onDismiss = onDismiss,
        title = stringResource(R.string.setting_schedule),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss),
            DialogButton(stringResource(R.string.action_save)) {
                onSave(on, start, end)
                onDismiss()
            },
        ),
    ) {
        SwitchRow(stringResource(R.string.schedule_on), on, { on = it }, summary = stringResource(R.string.schedule_on_summary))
        NavRow(stringResource(R.string.schedule_from), fmt.timeOfDay(start)) { picking = 0 }
        NavRow(stringResource(R.string.schedule_to), fmt.timeOfDay(end)) { picking = 1 }
    }

    picking?.let { which ->
        TimeDialog(
            title = stringResource(if (which == 0) R.string.schedule_from else R.string.schedule_to),
            minute = if (which == 0) start else end,
            onDismiss = { picking = null },
        ) { m ->
            if (which == 0) start = m else end = m
            on = true
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimeDialog(title: String, minute: Int, onDismiss: () -> Unit, onPick: (Int) -> Unit) {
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
