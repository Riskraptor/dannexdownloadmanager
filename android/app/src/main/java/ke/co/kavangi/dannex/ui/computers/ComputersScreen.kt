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
import androidx.compose.material.icons.rounded.Upload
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
import kotlinx.coroutines.flow.first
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
    val loaded by g.computers.loaded.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val uploads by g.uploads.items.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    // Shown: every computer's list asked every second.
    DisposableEffect(Unit) {
        g.computers.setPace(Computers.Pace.WATCHED)
        onDispose { g.computers.setPace(Computers.Pace.FOREGROUND) }
    }
    val connected = states.values.count { it.link == Link.CONNECTED }
    val slowRead = ke.co.kavangi.dannex.ui.oneui.settled(!loaded, afterMs = 200)
    // Pulled down: every computer asked now (one away is looked for at once, not after its wait),
    // the circle shown until each has answered.
    ke.co.kavangi.dannex.ui.oneui.Refreshable(onRefresh = {
        val asked = System.currentTimeMillis()
        g.computers.refresh()
        kotlinx.coroutines.withTimeoutOrNull(4_000) {
            g.computers.states.first { m -> m.values.all { it.updatedAt >= asked } }
        }
    }) {
    LargeTitleScreen(
        title = stringResource(R.string.computers_title),
        subtitle = when {
            !loaded -> null
            list.isEmpty() -> stringResource(R.string.computers_subtitle_none)
            else -> pluralStringResource(R.plurals.connected_count, connected, connected)
        },
        bottomSpace = if (list.isEmpty()) FloatingBarSpace else ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace,
    ) {
        if (!loaded) {
            // The paired computers not read yet: a card's shape if it lasts, never "pair a computer" for a moment.
            if (slowRead) item(key = "loading") { ke.co.kavangi.dannex.ui.oneui.SkeletonComputer(Modifier.animateItem()) }
            return@LargeTitleScreen
        }
        if (list.isEmpty()) {
            item(key = "empty") {
                EmptyState(
                    title = stringResource(R.string.computers_empty_title),
                    text = stringResource(R.string.computers_empty_text),
                    scene = ke.co.kavangi.dannex.ui.oneui.Scene.COMPUTER,
                    action = { PillButton(stringResource(R.string.action_pair), icon = Icons.Rounded.QrCodeScanner, onClick = openPair) },
                )
            }
            item(key = "steps") { PairSteps() }
            return@LargeTitleScreen
        }
        items(list, key = { it.caSha256 }) { c ->
            val s = states[c.caSha256]
            if (s == null) {
                // Not asked yet: its card's shape, not a blank.
                ke.co.kavangi.dannex.ui.oneui.SkeletonComputer(Modifier.animateItem())
                return@items
            }
            Box(Modifier.animateItem()) {
                ComputerCard(s, fmt, onOpen = { openComputer(c.caSha256) }, onRetry = { g.computers.refresh(c.caSha256) }, onPair = openPair)
            }
        }
        // The outbox: what goes to the computers now, one line, to the full list.
        val sending = uploads.count { it.state != ke.co.kavangi.dannex.data.DownloadState.DONE }
        if (sending > 0) {
            item(key = "outbox") {
                Card(Modifier.animateItem()) {
                    OneRow(
                        title = pluralStringResource(R.plurals.sending_count, sending, sending),
                        summary = uploads.firstOrNull { it.state != ke.co.kavangi.dannex.data.DownloadState.DONE }?.name,
                        leading = { PlumBadge(Icons.Rounded.Upload) },
                        trailing = { Text(stringResource(R.string.action_see_all), style = MaterialTheme.typography.labelLarge, color = Ddm.colors.accent) },
                        onClick = openSend,
                    )
                }
            }
        }
        item(key = "pair") {
            Card {
                OneRow(
                    title = stringResource(R.string.action_send_files),
                    summary = stringResource(R.string.send_subtitle),
                    leading = { IconBadge(Icons.Rounded.Upload, Ddm.colors.plum) },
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
}

/** Where to find the pairing code on the computer. */
@Composable
fun PairSteps() {
    SectionHeader(stringResource(R.string.pair_steps_title))
    Card {
        listOf(R.string.pair_step_1, R.string.pair_step_2, R.string.pair_step_3).forEachIndexed { i, s ->
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalAlignment = Alignment.Top) {
                Box(
                    Modifier.size(28.dp).clip(CircleShape).background(Ddm.colors.sky),
                    contentAlignment = Alignment.Center,
                ) { Text(rememberFormats().count((i + 1).toLong()), style = MaterialTheme.typography.labelMedium, color = Ddm.colors.amber) }
                Spacer(Modifier.width(14.dp))
                Text(stringResource(s), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
