package ke.co.kavangi.dannex.ui.queues

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DriveFileRenameOutline
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueNetwork
import ke.co.kavangi.dannex.data.WhenDone
import ke.co.kavangi.dannex.downloads.problemText
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.DragGrip
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.ReorderState
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.oneui.moved
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.rememberReorderState
import ke.co.kavangi.dannex.ui.oneui.reorderActions
import ke.co.kavangi.dannex.ui.oneui.reorderable
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.FileTile
import ke.co.kavangi.dannex.ui.phone.SkyButton
import ke.co.kavangi.dannex.ui.phone.downloadLine
import ke.co.kavangi.dannex.ui.phone.stars
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.rememberPhoneAsks
import ke.co.kavangi.dannex.ui.settings.Ask
import ke.co.kavangi.dannex.ui.settings.Choice
import ke.co.kavangi.dannex.ui.settings.DayPicker
import ke.co.kavangi.dannex.ui.settings.LIMITS
import ke.co.kavangi.dannex.ui.settings.StepDialog
import ke.co.kavangi.dannex.ui.settings.TimeDialog
import ke.co.kavangi.dannex.ui.settings.TimeField
import ke.co.kavangi.dannex.ui.settings.ValueRow
import ke.co.kavangi.dannex.ui.settings.daysText
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import kotlinx.coroutines.launch

/** What is being asked on a queue's page. */
internal enum class QueueAsk { NAME, START, STOP, AT_ONCE, LIMIT, TRIES, NETWORK, WHEN_DONE }

/** One queue's page: where it stands, when it runs, how, and what waits in it, in an order that can be changed. */
@Composable
fun QueueScreen(id: Long, onBack: () -> Unit, openDownload: (Long) -> Unit) {
    val g = rememberGraph()
    val vm: QueuesViewModel = viewModel { QueuesViewModel(g) }
    val fmt = rememberFormats()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val asks = rememberPhoneAsks()
    val queues by vm.queues.collectAsStateWithLifecycle()
    val live by g.downloads.live.collectAsStateWithLifecycle()
    val v = queues?.firstOrNull { it.q.id == id }
    // Removed (here, or by a settings file): its page goes too.
    val gone = queues != null && v == null
    LaunchedEffect(gone) { if (gone) onBack() }
    var ask by remember { mutableStateOf<QueueAsk?>(null) }
    val list = rememberLazyListState()
    var order by remember { mutableStateOf<List<Long>?>(null) }
    val items = v?.items.orEmpty()
    val shown = order?.let { ids -> ids.mapNotNull { i -> items.firstOrNull { it.id == i } } } ?: items
    fun keep(ids: List<Long>) {
        order = ids
        scope.launch {
            vm.orderInside(id, ids)
            order = null
        }
    }
    val drag = rememberReorderState(
        list, movable = { it is Long },
        onMove = { a, b -> order = moved(order ?: items.map { it.id }, a as Long, b as Long) },
        onDone = { order?.let(::keep) },
    )
    val late = v?.q?.timed == true && !rememberExactAlarms()
    LargeTitleScreen(
        title = v?.q?.label(context).orEmpty(),
        navigation = { BackButton(onBack) },
        actions = {
            if (v != null) {
                ActionIcon(Icons.Rounded.DriveFileRenameOutline, stringResource(R.string.queue_rename)) { ask = QueueAsk.NAME }
                if (id != QueueEntity.MAIN) ActionIcon(Icons.Rounded.DeleteOutline, stringResource(R.string.queue_remove)) { vm.remove(v) }
            }
        },
        state = list,
        bottomSpace = 24.dp,
    ) {
        if (v == null) return@LargeTitleScreen
        item(key = "hero") { QueueHero(v, fmt) { if (v.open) vm.stop(v.q) else vm.start(v.q) } }
        if (late) item(key = "late") { LateCard(Modifier.animateItem()) }
        item(key = "rules") {
            Column { QueueRulesPart(v.q, fmt, change = { edit -> vm.change(id, edit) }, ask = { ask = it }) }
        }
        item(key = "inside") { SectionHeader(stringResource(R.string.queue_inside)) }
        if (shown.isEmpty()) {
            item(key = "none") {
                Text(
                    stringResource(R.string.queue_inside_none), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary,
                    modifier = Readable.padding(horizontal = 28.dp, vertical = 4.dp),
                )
            }
        }
        itemsIndexed(shown, key = { _, d -> d.id }, contentType = { _, _ -> "download" }) { i, d ->
            CardSegment(i, shown.size, reorderable(drag, d.id)) {
                InsideRow(
                    Entry.Download(d, live[d.id]), fmt, { g.downloads.problemText(Problem.of(it)) }, v.standing.words(context, fmt, v.q.timed),
                    drag.takeIf { shown.size > 1 },
                    onUp = if (i > 0) ({ keep(moved(shown.map { it.id }, d.id, shown[i - 1].id)) }) else null,
                    onDown = if (i < shown.lastIndex) ({ keep(moved(shown.map { it.id }, d.id, shown[i + 1].id)) }) else null,
                ) { openDownload(d.id) }
            }
        }
    }
    if (v != null) {
        val others = queues.orEmpty().filter { it.q.id != id }.map { it.q.label(context) }
        QueueAsks(
            ask, v.q, others, fmt, { ask = null },
            // Told at the end: Android is asked for notifications when that is picked.
            tells = { then -> asks(then) },
        ) { edit -> vm.change(id, edit) }
    }
}

/** The night band of one queue: where it stands, its hours on the day's line, what waits, and Start now or Stop. */
@Composable
internal fun QueueHero(v: QueueView, fmt: Formats, onRun: () -> Unit) {
    val c = Ddm.colors
    val context = LocalContext.current
    Column(
        Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(RoundedCornerShape(26.dp)).background(c.skyBrush()).stars(c).testTag("queue-hero")
            .neverShrink(v.q.id).padding(start = 20.dp, end = 12.dp, top = 18.dp, bottom = 18.dp),
    ) {
        // Stopped by the person: that, large; when it opens again goes with what waits.
        val stopped = v.standing as? ke.co.kavangi.dannex.queues.Standing.Stopped
        val head = if (stopped != null) stringResource(R.string.queue_stopped) else v.standing.words(context, fmt, v.q.timed)
        val load = listOfNotNull(stopped?.opens?.let { ke.co.kavangi.dannex.queues.startsText(context, fmt, it, System.currentTimeMillis()) }, queueLoad(v, fmt)).joinToString(" · ")
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(head, style = MaterialTheme.typography.headlineMedium, color = c.onSky)
                Text(load, style = Ddm.figures, color = c.onSkySecondary)
            }
            SkyButton(
                if (v.open) Icons.Rounded.Stop else Icons.Rounded.PlayArrow, stringResource(if (v.open) R.string.action_stop else R.string.action_start_now),
                strong = !v.open, onClick = onRun,
            )
        }
        if (v.q.timed) {
            Spacer(Modifier.height(12.dp))
            DayLine(v.q, v.nowMinute, Modifier.padding(end = 8.dp))
            Text(queueHours(v.q, fmt) + " · " + daysText(v.q.days), style = Ddm.figures, color = c.onSkySecondary, modifier = Modifier.padding(top = 2.dp, end = 8.dp))
        }
    }
}

/** Every rule of queue [q], each applied as it is changed. */
@Composable
internal fun QueueRulesPart(q: QueueEntity, fmt: Formats, change: ((QueueEntity) -> QueueEntity) -> Unit, ask: (QueueAsk) -> Unit) {
    val c = Ddm.colors
    SectionHeader(stringResource(R.string.settings_section_when))
    Card {
        SwitchRow(stringResource(R.string.queue_timed), q.timed, { on -> change { it.copy(timed = on) } }, summary = stringResource(if (q.timed) R.string.queue_timed_on else R.string.queue_timed_off))
        if (q.timed) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 16.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    TimeField(stringResource(R.string.queue_start), fmt.timeOfDay(q.startMinute), Modifier.weight(1f)) { ask(QueueAsk.START) }
                    if (q.stops) TimeField(stringResource(R.string.queue_stop), fmt.timeOfDay(q.stopMinute), Modifier.weight(1f)) { ask(QueueAsk.STOP) }
                }
                if (q.stops && q.stopMinute <= q.startMinute) {
                    Text(stringResource(R.string.window_overnight), style = MaterialTheme.typography.bodySmall, color = c.textSecondary, modifier = Modifier.padding(top = 6.dp))
                }
                Spacer(Modifier.height(14.dp))
                DayPicker(q.days) { d -> change { it.copy(days = d) } }
                FlowRow(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(stringResource(R.string.days_every), q.days == Days.ALL) { change { it.copy(days = Days.ALL) } }
                    FilterChip(stringResource(R.string.days_weekdays), q.days == Days.WEEKDAYS) { change { it.copy(days = Days.WEEKDAYS) } }
                    FilterChip(stringResource(R.string.days_weekend), q.days == Days.WEEKEND) { change { it.copy(days = Days.WEEKEND) } }
                }
            }
            Divider()
            SwitchRow(
                stringResource(R.string.queue_stops), q.stops, { on -> change { it.copy(stops = on) } },
                summary = stringResource(if (q.stops) R.string.queue_stops_on else R.string.queue_stops_off),
            )
        }
    }
    SectionHeader(stringResource(R.string.queue_how))
    Card {
        ValueRow(stringResource(R.string.queue_files), filesText(q.atOnce)) { ask(QueueAsk.AT_ONCE) }
        Divider()
        ValueRow(stringResource(R.string.setting_speed_limit), limitText(q.limitKbps, fmt)) { ask(QueueAsk.LIMIT) }
        Divider()
        ValueRow(stringResource(R.string.setting_retry_count), triesText(q.tries)) { ask(QueueAsk.TRIES) }
        Divider()
        ValueRow(stringResource(R.string.queue_network), networkText(q.network)) { ask(QueueAsk.NETWORK) }
        Divider()
        SwitchRow(stringResource(R.string.queue_charging), q.charging, { on -> change { it.copy(charging = on) } }, summary = stringResource(R.string.queue_charging_note))
    }
    SectionHeader(stringResource(R.string.queue_when_done))
    Card { ValueRow(stringResource(R.string.queue_when_done_row), whenDoneText(q.whenDone)) { ask(QueueAsk.WHEN_DONE) } }
}

/** The question [ask] about queue [q], answered into [change]. */
@Composable
private fun QueueAsks(
    ask: QueueAsk?,
    q: QueueEntity,
    others: List<String>,
    fmt: Formats,
    dismiss: () -> Unit,
    tells: (() -> Unit) -> Unit,
    change: ((QueueEntity) -> QueueEntity) -> Unit,
) {
    val context = LocalContext.current
    when (ask) {
        null -> Unit
        QueueAsk.NAME -> NameDialog(q.label(context), others, dismiss) { name -> change { it.copy(name = name) } }
        QueueAsk.START -> TimeDialog(stringResource(R.string.queue_start), q.startMinute, dismiss) { m -> change { it.copy(startMinute = m) } }
        QueueAsk.STOP -> TimeDialog(stringResource(R.string.queue_stop), q.stopMinute, dismiss) { m -> change { it.copy(stopMinute = m) } }
        QueueAsk.AT_ONCE -> {
            val values = (0..QueueEntity.MAX_AT_ONCE).toList()
            val labels = values.map { filesText(it) }
            StepDialog(Ask.Steps(stringResource(R.string.queue_files), values, q.atOnce, { labels[it] }, stringResource(R.string.queue_files_note)) { n -> change { it.copy(atOnce = n) } }, dismiss)
        }
        QueueAsk.LIMIT -> {
            val none = stringResource(R.string.limit_none)
            StepDialog(
                Ask.Steps(stringResource(R.string.setting_speed_limit), LIMITS, q.limitKbps, { if (it == 0) none else fmt.speed(it * 1024L) }, stringResource(R.string.queue_limit_note)) { n ->
                    change { it.copy(limitKbps = n) }
                },
                dismiss,
            )
        }
        QueueAsk.TRIES -> {
            val values = listOf(QueueEntity.AS_SETTINGS, 0, 1, 2, 3, 5, 10, 20)
            val labels = values.associateWith { triesText(it) }
            StepDialog(Ask.Steps(stringResource(R.string.setting_retry_count), values, q.tries, { labels.getValue(it) }) { n -> change { it.copy(tries = n) } }, dismiss)
        }
        QueueAsk.NETWORK -> Choice(stringResource(R.string.queue_network), QueueNetwork.entries.map { it to networkText(it) }, q.network, dismiss) { n -> change { it.copy(network = n) } }
        QueueAsk.WHEN_DONE -> Choice(stringResource(R.string.queue_when_done), WhenDone.entries.map { it to whenDoneText(it) }, q.whenDone, dismiss) { w ->
            if (w == WhenDone.NOTHING) change { it.copy(whenDone = w) } else tells { change { it.copy(whenDone = w) } }
        }
    }
}

@Composable
private fun filesText(n: Int): String = if (n == 0) stringResource(R.string.queue_files_shared) else pluralStringResource(R.plurals.files_count, n, n)

@Composable
private fun limitText(kbps: Int, fmt: Formats): String = if (kbps == 0) stringResource(R.string.limit_none) else fmt.speed(kbps * 1024L)

@Composable
private fun triesText(n: Int): String = when (n) {
    QueueEntity.AS_SETTINGS -> stringResource(R.string.queue_as_settings)
    0 -> stringResource(R.string.setting_retry_never)
    1 -> stringResource(R.string.setting_retry_once)
    else -> pluralStringResource(R.plurals.setting_retry_times, n, n)
}

@Composable
private fun networkText(n: QueueNetwork): String = stringResource(
    when (n) {
        QueueNetwork.SETTINGS -> R.string.queue_as_settings
        QueueNetwork.WIFI -> R.string.queue_network_wifi
        QueueNetwork.ANY -> R.string.queue_network_any
    },
)

@Composable
private fun whenDoneText(w: WhenDone): String = stringResource(
    when (w) {
        WhenDone.NOTHING -> R.string.queue_done_nothing
        WhenDone.NOTIFY -> R.string.queue_done_notify
        WhenDone.STOP_ALL -> R.string.queue_done_stop_all
    },
)

/** A download waiting in the queue: its file, where it stands, and the handle its place is changed by. */
@Composable
internal fun InsideRow(
    e: Entry.Download,
    fmt: Formats,
    problem: (String?) -> String,
    queue: String,
    drag: ReorderState?,
    onUp: (() -> Unit)?,
    onDown: (() -> Unit)?,
    onOpen: () -> Unit,
) {
    val (line, tint) = downloadLine(e, fmt, problem, queue)
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onOpen)
            .reorderActions(stringResource(R.string.action_move_up), stringResource(R.string.action_move_down), onUp, onDown)
            .heightIn(min = 64.dp).padding(start = 18.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FileTile(e.d, size = 40.dp)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f).neverShrink(e.key), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(e.d.fileName, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(line, style = Ddm.figures, color = tint ?: Ddm.colors.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (drag != null) DragGrip(drag, e.d.id) else Spacer(Modifier.width(12.dp))
    }
}
