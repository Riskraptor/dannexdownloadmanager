package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.Segments
import ke.co.kavangi.dannex.downloads.SpeedLine
import ke.co.kavangi.dannex.downloads.resumes
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import kotlinx.coroutines.delay

/** What the page says about a download besides its row: words that need the app around it. */
data class DownloadFacts(
    val line: Pair<String, androidx.compose.ui.graphics.Color?>,
    /** Its queue's name, or null: in none. */
    val queue: String? = null,
    /** What its queue says about it ("Starts at 01:00"). */
    val queueNote: String? = null,
    /** The computer that sent it. */
    val from: String? = null,
    val moving: Boolean = false,
    /** Its speeds over the last minute, the oldest first. */
    val speeds: List<Long> = emptyList(),
)

/** One download's own page: what its connections do, how fast it goes, where it is saved, whether it can resume. */
@Composable
fun DownloadPage(id: Long, onBack: () -> Unit, openPage: (String) -> Unit) {
    val g = rememberGraph()
    val vm: PhoneViewModel = viewModel { PhoneViewModel(g) }
    val fmt = rememberFormats()
    val context = LocalContext.current
    val snacks = rememberSnackState()
    val queues by g.queues.list.collectAsStateWithLifecycle()
    val read by remember(id) { vm.entry(id) }.collectAsStateWithLifecycle(null)
    val asks = rememberDownloadAsks(vm, snacks, queues)
    val acts = remember(vm, asks, context) { actsOf(context, vm, asks) }
    var menu by rememberSaveable { mutableStateOf(false) }
    val e = read?.e
    // Off the list (removed here, or cleared): the list says it and offers the Undo.
    val gone = read != null && e == null
    LaunchedEffect(gone) { if (gone) onBack() }
    val facts = e?.let { rememberFacts(it, vm, fmt) }

    Box(Modifier.fillMaxSize()) {
        LargeTitleScreen(
            title = stringResource(R.string.download_page_title),
            navigation = { BackButton(onBack) },
            actions = { if (e != null) ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more)) { menu = true } },
        ) {
            if (e != null && facts != null) {
                item(key = "download") {
                    Column { DownloadDetails(e, fmt, facts, acts, openPage) }
                }
            }
        }
        SnackHost(snacks, Modifier.align(Alignment.BottomCenter))
    }
    if (menu && e != null && facts != null) DownloadSheet(e, fmt, facts.line, acts, onDismiss = { menu = false }, onDetails = null)
}

/** [e]'s facts, its speed line looked at twice a second while it runs. */
@Composable
fun rememberFacts(e: Entry.Download, vm: PhoneViewModel, fmt: Formats): DownloadFacts {
    val g = rememberGraph()
    val context = LocalContext.current
    val d = e.d
    val queues by g.queues.list.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val moving by vm.moving.collectAsStateWithLifecycle()
    val speeds by produceState(vm.speeds(d.id), d.id, e.running) {
        value = vm.speeds(d.id)
        while (e.running) {
            delay(500)
            value = vm.speeds(d.id)
        }
    }
    val queue = queues.firstOrNull { it.id == d.queueId }
    val note = queue?.takeIf { d.state != DownloadState.DONE }?.let { g.queues.standing(it).words(context, fmt, it.timed) }
    return DownloadFacts(
        line = downloadLine(e, fmt, vm::problemText, note),
        queue = queue?.label(context),
        queueNote = note,
        from = d.computerId?.let { id -> computers.firstOrNull { it.caSha256 == id }?.name },
        moving = d.id in moving,
        speeds = speeds,
    )
}

/** The page's content: on its own page on phones, in the pane beside the list on wide screens. */
@Composable
fun ColumnScope.DownloadDetails(e: Entry.Download, fmt: Formats, facts: DownloadFacts, acts: DownloadActs, openPage: (String) -> Unit) {
    DownloadHero(e, fmt, facts, acts)
    DownloadCard(e, fmt, facts, acts, openPage)
}

/**
 * The night band of one download: its name, its speed (or where it stands) large, its
 * connections as stretches of one bar, the last minute's speed as a line, and the one thing to
 * do with it.
 */
@Composable
private fun DownloadHero(e: Entry.Download, fmt: Formats, facts: DownloadFacts, acts: DownloadActs) {
    val c = Ddm.colors
    val d = e.d
    val done = d.state == DownloadState.DONE
    val running = e.running && e.live != null
    Column(
        Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(RoundedCornerShape(26.dp)).background(c.skyBrush()).stars(c).testTag("download-hero")
            .neverShrink(d.id).padding(start = 20.dp, end = 12.dp, top = 18.dp, bottom = 20.dp),
    ) {
        Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            FileTile(d, size = 44.dp, onSky = true)
            Spacer(Modifier.width(14.dp))
            Text(d.fileName, style = MaterialTheme.typography.titleMedium, color = c.onSky, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        }
        Spacer(Modifier.height(14.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            val big = when {
                running && e.live.finishing -> stringResource(R.string.status_finishing)
                // A video looked up, or put together: no speed to show.
                running && e.live.step != null && !e.recording -> stepText(e.live, fmt)
                running -> fmt.speed(e.live.speed)
                done -> fmt.size(d.size.coerceAtLeast(d.done))
                else -> stringResource(stateWord(d))
            }
            Text(big, style = MaterialTheme.typography.headlineLarge, color = c.onSky, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            val (label, icon) = mainAction(d, e.recording)
            val strong = done || d.state == DownloadState.PAUSED || d.state == DownloadState.ERROR || heldByQueue(d)
            SkyButton(icon, stringResource(label), strong) {
                when {
                    done -> acts.open(d)
                    heldByQueue(d) -> acts.now(d)
                    else -> acts.toggle(e)
                }
            }
        }
        val amounts = if (e.recording) stepText(e.live!!, fmt) else listOfNotNull(
            if (e.size > 0) stringResource(R.string.done_of, fmt.size(e.have), fmt.size(e.size)) else if (e.have > 0) fmt.size(e.have) else null,
            if (e.size > 0) fmt.percent(e.have, e.size) else null,
            if (running) fmt.timeLeft(e.size, e.have, e.speed) else null,
        ).joinToString(" · ")
        val why = when {
            done -> d.finishedAt?.let { stringResource(R.string.finished_at, fmt.moment(it)) }
            running || d.state == DownloadState.PAUSED -> null
            else -> facts.line.first
        }
        Column(Modifier.padding(end = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (!done && amounts.isNotEmpty()) Text(amounts, style = Ddm.figures, color = c.onSkySecondary)
            if (why != null) Text(why, style = MaterialTheme.typography.bodyMedium, color = if (d.state == DownloadState.ERROR) c.amber else c.onSkySecondary)
            if (!done) {
                val kept = e.live?.parts?.takeIf { it.isNotEmpty() } ?: remember(d.segments) { runCatching { Segments.decode(d.segments) }.getOrDefault(emptyList()) }
                // No parts kept (one connection, or a download from before): what it has, as one stretch from the start.
                val parts = kept.ifEmpty { if (e.have > 0) listOf(ke.co.kavangi.dannex.downloads.Segment(0, e.size - 1, e.have)) else emptyList() }
                val many = e.live?.connections ?: 0
                val said = if (running && many > 0) pluralStringResource(R.plurals.connections_count, many, many) else stringResource(stateWord(d))
                Spacer(Modifier.height(10.dp))
                if (e.size > 0) {
                    ConnectionsBar(parts, e.size, running, said)
                } else {
                    // Its size isn't known: the comet crossing, as everywhere.
                    CometProgress(if (running) null else 0f, if (running) Flow.RUNNING else Flow.PAUSED, height = 10.dp, track = c.onSky.copy(alpha = 0.14f))
                }
                if (running && many > 0) Text(said, style = MaterialTheme.typography.bodySmall, color = c.onSkySecondary, modifier = Modifier.padding(top = 2.dp))
                if (facts.speeds.size > 1) SpeedPart(facts.speeds, fmt)
            }
        }
    }
}

/** The last minute's speed and its fastest moment. */
@Composable
private fun SpeedPart(speeds: List<Long>, fmt: Formats) {
    val c = Ddm.colors
    val fastest = stringResource(R.string.speed_fastest, fmt.speed(speeds.max()))
    Spacer(Modifier.height(14.dp))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(stringResource(R.string.speed_last_minute), style = MaterialTheme.typography.bodySmall, color = c.onSkySecondary, modifier = Modifier.weight(1f))
        Text(fastest, style = Ddm.figures, color = c.onSkySecondary)
    }
    Spacer(Modifier.height(6.dp))
    SpeedLineChart(speeds, SpeedLine.SIZE, stringResource(R.string.speed_last_minute) + ", " + fastest)
}

/** The state in one word, for the page's large line. */
private fun stateWord(d: DownloadEntity): Int = when (d.state) {
    DownloadState.QUEUED -> R.string.status_queued
    DownloadState.RUNNING -> R.string.status_connecting
    DownloadState.WAITING -> R.string.status_waiting
    DownloadState.PAUSED -> R.string.status_paused
    DownloadState.DONE -> R.string.status_complete
    DownloadState.ERROR -> R.string.status_failed
}

/** Where it is, where it came from, when: each a row, the ones that can change led on to the change. */
@Composable
private fun DownloadCard(e: Entry.Download, fmt: Formats, facts: DownloadFacts, acts: DownloadActs, openPage: (String) -> Unit) {
    val d = e.d
    val done = d.state == DownloadState.DONE
    val own = d.computerId == null
    val c = Ddm.colors
    val rows = buildList<@Composable () -> Unit> {
        add {
            OneRow(
                stringResource(R.string.info_saved_in),
                summary = if (facts.moving) stringResource(R.string.moving) else ltr(savedIn(d)),
                trailing = if (facts.moving) null else ({ Text(stringResource(R.string.action_move), style = MaterialTheme.typography.labelLarge, color = c.accent) }),
                onClick = if (facts.moving) null else ({ acts.move(d) }),
            )
        }
        if (!done && own) {
            add {
                OneRow(
                    stringResource(R.string.info_queue),
                    summary = listOfNotNull(facts.queue ?: stringResource(R.string.queue_none), facts.queueNote).joinToString(" · "),
                    trailing = { Text(stringResource(R.string.action_change), style = MaterialTheme.typography.labelLarge, color = c.accent) },
                    onClick = { acts.queue(d) },
                )
            }
        }
        // A broadcast being recorded can't be gone on with: stopped, it is its file (and Pause
        // all or its queue's rules stop it too, as this says).
        if (e.recording) add { OneRow(stringResource(R.string.info_recording_ends), summary = stringResource(R.string.recording_ends_note)) }
        if (!done && !e.recording) {
            add {
                OneRow(
                    stringResource(R.string.info_resume),
                    summary = stringResource(
                        when (resumes(d)) {
                            true -> R.string.info_resume_yes
                            false -> R.string.info_resume_no
                            null -> R.string.info_resume_unknown
                        },
                    ),
                )
            }
        }
        if (facts.from != null) add { OneRow(stringResource(R.string.info_sent_by), summary = facts.from) }
        if (acts.looks(d)) add { OneRow(stringResource(R.string.video_look_page), onClick = { acts.look(d) }) }
        if (own) {
            add {
                OneRow(
                    stringResource(R.string.info_address),
                    summary = ltr(addressOf(d)).let { if (it.length > 220) it.take(200) + "…" else it },
                    trailing = { ActionIcon(Icons.Rounded.ContentCopy, stringResource(R.string.action_copy_link), tint = c.accent) { acts.copyLink(d) } },
                    // A video's is its page.
                    onClick = if (d.media != null) ({ openPage(addressOf(d)) }) else null,
                )
            }
            // A video's addresses are looked up on its page again by themselves.
            if (!done && d.media == null) {
                add {
                    OneRow(stringResource(R.string.action_renew), summary = stringResource(R.string.renew_summary), onClick = { acts.address(d) })
                }
            }
            (d.page ?: d.referer)?.takeIf { it.startsWith("http") && it != addressOf(d) }?.let { page ->
                add { OneRow(stringResource(R.string.info_page), summary = ltr(page).let { if (it.length > 160) it.take(150) + "…" else it }, onClick = { openPage(page) }) }
            }
        }
        add { OneRow(stringResource(R.string.info_added), summary = fmt.date(d.addedAt)) }
        if (done) {
            d.finishedAt?.let { at -> add { OneRow(stringResource(R.string.info_finished), summary = fmt.date(at)) } }
            add { OneRow(stringResource(R.string.action_checksum), summary = stringResource(R.string.checksum_summary), onClick = { acts.checksum(d) }) }
        }
    }
    Card {
        rows.forEachIndexed { i, row ->
            if (i > 0) Divider()
            row()
        }
    }
}
