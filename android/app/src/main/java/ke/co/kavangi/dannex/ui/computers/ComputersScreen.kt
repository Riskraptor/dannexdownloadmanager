package ke.co.kavangi.dannex.ui.computers

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.ui.linkText
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm

/** The Computers tab: each paired computer, how it is reached, what it is doing. */
@Composable
fun ComputersScreen(openComputer: (String) -> Unit, openPair: () -> Unit, openSend: () -> Unit = {}) {
    val g = rememberGraph()
    val list by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    // Shown: every computer's list asked every second.
    DisposableEffect(Unit) {
        g.computers.setPace(Computers.Pace.WATCHED)
        onDispose { g.computers.setPace(Computers.Pace.FOREGROUND) }
    }
    val connected = states.values.count { it.link == Link.CONNECTED }
    LargeTitleScreen(
        title = stringResource(R.string.computers_title),
        subtitle = if (list.isEmpty()) stringResource(R.string.computers_subtitle_none)
        else pluralStringResource(R.plurals.connected_count, connected, connected),
        bottomSpace = if (list.isEmpty()) FloatingBarSpace else ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace,
    ) {
        if (list.isEmpty()) {
            item(key = "empty") {
                EmptyState(
                    title = stringResource(R.string.computers_empty_title),
                    text = stringResource(R.string.computers_empty_text),
                    action = { PillButton(stringResource(R.string.action_pair), icon = Icons.Rounded.QrCodeScanner, onClick = openPair) },
                )
            }
            item(key = "steps") { PairSteps() }
            return@LargeTitleScreen
        }
        items(list, key = { it.caSha256 }) { c ->
            val s = states[c.caSha256] ?: return@items
            ComputerCard(s, fmt) { openComputer(c.caSha256) }
        }
        item(key = "pair") {
            Card {
                OneRow(
                    title = stringResource(R.string.action_send_files),
                    summary = stringResource(R.string.send_subtitle),
                    leading = { IconBadge(Icons.Rounded.Computer, Ddm.colors.good) },
                    onClick = openSend,
                )
                OneRow(
                    title = stringResource(R.string.action_pair_another),
                    leading = { IconBadge(Icons.Rounded.Add, Ddm.colors.accent) },
                    onClick = openPair,
                )
            }
        }
    }
}

@Composable
private fun ComputerCard(s: ComputerState, fmt: ke.co.kavangi.dannex.core.Formats, onClick: () -> Unit) {
    val c = Ddm.colors
    val l = s.list
    val running = l?.downloads?.count { it.isRunning } ?: 0
    Card {
        OneRow(
            title = s.computer.name,
            titleMaxLines = 1,
            // Its summary changes every second (speed, state): the cards below stay put.
            modifier = Modifier.neverShrink(s.id),
            summary = buildList {
                add(linkText(s))
                if (s.link == Link.CONNECTED && l != null) {
                    if (running > 0) add(pluralStringResource(R.plurals.downloading_count, running, running) + " · " + fmt.speed(l.speed))
                    l.free?.let { add(stringResource(R.string.free_space, fmt.size(it))) }
                }
                if (s.waiting > 0) add(pluralStringResource(R.plurals.waiting_links, s.waiting, s.waiting))
            }.joinToString(" · "),
            leading = {
                Box(Modifier.size(46.dp).clip(RoundedCornerShape(15.dp)).background(c.accentSoft), contentAlignment = Alignment.Center) {
                    Icon(Icons.Rounded.Computer, contentDescription = null, tint = c.accent)
                    Box(
                        Modifier.align(Alignment.BottomEnd).size(14.dp).clip(CircleShape).background(c.card).padding(2.dp),
                    ) {
                        Box(
                            Modifier.size(10.dp).clip(CircleShape).background(
                                when (s.link) {
                                    Link.CONNECTED -> c.good
                                    Link.CONNECTING, Link.LOOKING -> c.warn
                                    Link.OFFLINE -> c.textSecondary
                                },
                            ),
                        )
                    }
                }
            },
            onClick = onClick,
        )
        // The running downloads at a glance.
        l?.downloads?.filter { it.isRunning }?.take(3)?.forEach { d ->
            Column(Modifier.fillMaxWidth().padding(start = 82.dp, end = 20.dp, bottom = 12.dp)) {
                Text(d.file, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Progress(d.size?.takeIf { it > 0 }?.let { d.downloaded.toFloat() / it }, Modifier.padding(top = 4.dp))
            }
        }
    }
}

/** Where to find the pairing code on the computer. */
@Composable
fun PairSteps() {
    SectionHeader(stringResource(R.string.pair_steps_title))
    Card {
        listOf(R.string.pair_step_1, R.string.pair_step_2, R.string.pair_step_3).forEachIndexed { i, s ->
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalAlignment = Alignment.Top) {
                Box(
                    Modifier.size(26.dp).clip(CircleShape).background(Ddm.colors.accentSoft),
                    contentAlignment = Alignment.Center,
                ) { Text("${i + 1}", style = MaterialTheme.typography.labelMedium, color = Ddm.colors.accent) }
                Spacer(Modifier.width(14.dp))
                Text(stringResource(s), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
