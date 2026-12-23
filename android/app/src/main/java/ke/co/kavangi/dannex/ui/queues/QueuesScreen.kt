package ke.co.kavangi.dannex.ui.queues

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Alarm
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.queues.QueueAlarm
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.DragGrip
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.ReorderState
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.moved
import ke.co.kavangi.dannex.ui.oneui.rememberReorderState
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.oneui.reorderActions
import ke.co.kavangi.dannex.ui.oneui.reorderable
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.settings.Ask
import ke.co.kavangi.dannex.ui.settings.TextDialog
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch

/** The phone's queues, each with its hours, what waits in it, and Start now or Stop. */
@Composable
fun QueuesScreen(onBack: () -> Unit, openQueue: (Long) -> Unit) {
    val g = rememberGraph()
    val vm: QueuesViewModel = viewModel { QueuesViewModel(g) }
    val fmt = rememberFormats()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val queues by vm.queues.collectAsStateWithLifecycle()
    val snacks = rememberSnackState()
    val list = rememberLazyListState()
    var naming by rememberSaveable { mutableStateOf(false) }
    // The order while a card is dragged, until the database has it.
    var order by remember { mutableStateOf<List<Long>?>(null) }
    val all = queues.orEmpty()
    val shown = order?.let { ids -> ids.mapNotNull { id -> all.firstOrNull { it.q.id == id } } } ?: all
    fun keep(ids: List<Long>) {
        order = ids
        scope.launch {
            vm.order(ids)
            order = null
        }
    }
    val drag = rememberReorderState(
        list, movable = { it is Long && it != QueueEntity.MAIN },
        onMove = { a, b -> order = moved(order ?: all.map { it.q.id }, a as Long, b as Long) },
        onDone = { order?.let(::keep) },
    )
    val undo = stringResource(R.string.action_undo)
    val res = LocalResources.current
    LaunchedEffect(Unit) { vm.removed.collect { snacks.show(res.getString(R.string.queue_removed, it.queue.label(context)), undo, it.undo) } }
    val late = all.any { it.q.timed } && !rememberExactAlarms()

    Box(Modifier.fillMaxSize()) {
        LargeTitleScreen(title = stringResource(R.string.queues_title), navigation = { BackButton(onBack) }, state = list, bottomSpace = 24.dp) {
            item(key = "about") {
                Text(
                    stringResource(R.string.queues_about), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary,
                    modifier = Readable.padding(horizontal = 28.dp, vertical = 8.dp),
                )
            }
            if (late) item(key = "late") { LateCard(Modifier.animateItem()) }
            itemsIndexed(shown, key = { _, v -> v.q.id }, contentType = { _, _ -> "queue" }) { i, v ->
                QueueCard(
                    v, fmt, reorderable(drag, v.q.id), drag.takeIf { i > 0 && shown.size > 2 },
                    onUp = if (i > 1) ({ keep(moved(shown.map { it.q.id }, v.q.id, shown[i - 1].q.id)) }) else null,
                    onDown = if (i > 0 && i < shown.lastIndex) ({ keep(moved(shown.map { it.q.id }, v.q.id, shown[i + 1].q.id)) }) else null,
                    onOpen = { openQueue(v.q.id) },
                ) { if (v.open) vm.stop(v.q) else vm.start(v.q) }
            }
            if (queues != null) {
                item(key = "add") {
                    Box(Readable.animateItem().padding(horizontal = 20.dp, vertical = 14.dp)) {
                        PillButton(stringResource(R.string.queue_add), Modifier.fillMaxWidth().testTag("queue-add"), icon = Icons.Rounded.Add) { naming = true }
                    }
                }
            }
        }
        SnackHost(snacks, Modifier.align(Alignment.BottomCenter))
    }
    if (naming) NameDialog(null, all.map { it.q.label(context) }, { naming = false }) { name -> vm.add(name) { openQueue(it) } }
}

/** A queue's name, a new one's ([now] null) or another for one there is: not empty, not another queue's. */
@Composable
internal fun NameDialog(now: String?, taken: List<String>, onDismiss: () -> Unit, onSet: (String) -> Unit) {
    val used = stringResource(R.string.queue_name_taken)
    TextDialog(
        Ask.Text(
            title = stringResource(if (now == null) R.string.queue_add else R.string.queue_rename),
            value = now.orEmpty(),
            hint = stringResource(R.string.queue_name_hint),
            note = null,
            number = false,
            check = { t -> used.takeIf { _ -> taken.any { it != now && it.equals(t.trim(), ignoreCase = true) } } },
        ) { if (it.isNotBlank()) onSet(it.take(MAX_NAME)) },
        onDismiss,
    )
}

private const val MAX_NAME = 40

/** Whether alarms come on the minute, looked at again each time the app comes back (from Android's page for it). */
@Composable
internal fun rememberExactAlarms(): Boolean {
    val context = LocalContext.current
    var exact by remember { mutableStateOf(QueueAlarm.exactAllowed(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { exact = QueueAlarm.exactAllowed(context) }
    return exact
}

/** Why a queue may start late, and the way to let it start on the minute. */
@Composable
internal fun LateCard(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    Card(modifier) {
        OneRow(
            stringResource(R.string.exact_title), summary = stringResource(R.string.exact_text),
            leading = { IconBadge(Icons.Rounded.Alarm, Ddm.colors.warn) },
            trailing = { Text(stringResource(R.string.action_allow), style = MaterialTheme.typography.labelLarge, color = Ddm.colors.accent) },
            onClick = { SystemPages.exactAlarms(context) },
        )
    }
}

/** A queue's card. [drag]: the order it can be dragged in; null for the main one, always the first. */
@Composable
internal fun QueueCard(
    v: QueueView,
    fmt: Formats,
    modifier: Modifier,
    drag: ReorderState?,
    onUp: (() -> Unit)?,
    onDown: (() -> Unit)?,
    onOpen: () -> Unit,
    onRun: () -> Unit,
) {
    val c = Ddm.colors
    val context = LocalContext.current
    val q = v.q
    val (tint, dot) = when (v.standing) {
        is Standing.Open -> c.good to c.good
        is Standing.Closed -> c.textSecondary to c.accent
        is Standing.Stopped -> c.warn to c.warn
    }
    Column(
        Readable.then(modifier).padding(horizontal = 12.dp, vertical = 6.dp).clip(CardShape).background(c.card)
            .then(if (c.dark) Modifier else Modifier.border(0.7.dp, c.divider, CardShape))
            .clickable(role = Role.Button, onClick = onOpen)
            .reorderActions(stringResource(R.string.action_move_up), stringResource(R.string.action_move_down), onUp, onDown)
            .testTag("queue-${q.id}")
            .padding(start = 20.dp, end = 8.dp, top = 14.dp, bottom = 14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(q.label(context), style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                val lead = MaterialTheme.typography.bodyMedium.lineHeight
                val line = if (lead.isSp) with(androidx.compose.ui.platform.LocalDensity.current) { lead.toDp() } else 20.dp
                Row(verticalAlignment = Alignment.Top) {
                    // Beside the first line when the words take two.
                    Box(Modifier.padding(top = (line - 8.dp) / 2).size(8.dp).clip(CircleShape).background(dot))
                    Spacer(Modifier.width(8.dp))
                    Text(v.standing.words(context, fmt, q.timed), style = MaterialTheme.typography.bodyMedium, color = tint)
                }
            }
            if (drag != null) DragGrip(drag, q.id) else Spacer(Modifier.width(12.dp))
        }
        if (q.timed) {
            Spacer(Modifier.height(12.dp))
            FlowRow(Modifier.padding(end = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                DayDots(q.days)
                Text(queueHours(q, fmt), style = Ddm.figures, color = c.text)
            }
        }
        val terms = queueTerms(q, fmt)
        if (terms != null) Text(terms, style = MaterialTheme.typography.bodySmall, color = c.textSecondary, modifier = Modifier.padding(top = 10.dp, end = 12.dp))
        Spacer(Modifier.height(if (terms != null) 4.dp else 10.dp))
        Row(Modifier.padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(queueLoad(v, fmt), style = Ddm.figures, color = if (v.items.isEmpty()) c.textSecondary else c.text, modifier = Modifier.weight(1f).padding(end = 10.dp))
            RunButton(v.open, onRun)
        }
    }
}

/** Start now, or Stop while it runs. */
@Composable
private fun RunButton(open: Boolean, onClick: () -> Unit) = SoftButton(
    stringResource(if (open) R.string.action_stop else R.string.action_start_now), icon = if (open) Icons.Rounded.Stop else Icons.Rounded.PlayArrow, onClick = onClick,
)
