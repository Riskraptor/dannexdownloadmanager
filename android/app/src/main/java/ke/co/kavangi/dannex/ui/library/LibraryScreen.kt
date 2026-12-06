package ke.co.kavangi.dannex.ui.library

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.clickable
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.player.Media
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.Bone
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SkeletonFile
import ke.co.kavangi.dannex.ui.oneui.Waiting
import ke.co.kavangi.dannex.ui.oneui.settled
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

private data class Playable(val key: String, val title: String, val name: String, val summary: String, val play: () -> Unit)

/** The Player tab: what can be played, wherever it is (this phone, a torrent coming in, a computer). */
@Composable
fun LibraryScreen(openTorrent: (String) -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val fmt = rememberFormats()
    val scope = rememberCoroutineScope()
    val read by g.downloads.read.collectAsStateWithLifecycle()
    val downloads = read.orEmpty()
    val torrents by g.torrents.torrents.collectAsStateWithLifecycle()
    val listed by g.torrents.listed.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    // Null until read: the list is laid out once with its Continue row, not pushed down by it.
    val recentOrNull by remember { g.db.playback().recent(8) }.collectAsStateWithLifecycle(null)
    val recent = recentOrNull.orEmpty()
    // Everything on this phone read; its shapes meanwhile, if that lasts (never "nothing to play" for a moment).
    val ready = recentOrNull != null && read != null && listed
    val slowRead = settled(!ready, afterMs = 250)
    // A computer reached for the first time: its files' shapes until its list comes.
    val reaching = settled(states.values.any { it.link == Link.CONNECTING && it.list == null }, afterMs = 250)
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            runCatching { context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            PlayerActivity.play(context, uri, uri.lastPathSegment?.substringAfterLast('/') ?: "")
        }
    }
    val phone = downloads.filter { it.state == DownloadState.DONE && MediaKinds.isPlayable(it.fileName) }.map { d ->
        Playable("d${d.id}", d.fileName, d.fileName, fmt.size(d.size)) {
            val uri = d.contentUri?.let(Uri::parse) ?: g.storage.contentUri(File(d.dir, d.fileName))
            PlayerActivity.play(context, uri, d.fileName, folder = d.dir)
        }
    }
    val fromTorrents = torrents.flatMap { t ->
        t.files.filter { it.playable && it.wanted }.map { f ->
            Playable(
                "t${t.hash}/${f.index}", f.name, f.name,
                if (f.done >= f.size) fmt.size(f.size) else stringResource(R.string.library_streams, fmt.percent(f.done, f.size)),
            ) { PlayerActivity.playTorrent(context, t.hash, f.index, f.name, t.files.map { it.name }) }
        }
    }
    val fromComputers = states.values.filter { it.link == Link.CONNECTED }.flatMap { s ->
        val done = s.list?.downloads?.filter { it.isDone && MediaKinds.isPlayable(it.file) }.orEmpty()
        done.map { d ->
            Playable("c${s.id}/${d.id}", d.file, d.file, s.computer.name + " · " + fmt.size(d.size ?: d.downloaded)) {
                PlayerActivity.play(context, Media.remote(s.id, d.id), d.file, remoteNames = done.map { it.file })
            }
        }
    }

    val phoneTitle = stringResource(R.string.library_phone)
    val torrentsTitle = stringResource(R.string.library_torrents)
    val computersTitle = stringResource(R.string.library_computers)
    // Pulled down: the computers asked for their files now, the circle shown until each answered.
    ke.co.kavangi.dannex.ui.oneui.Refreshable(onRefresh = {
        val asked = System.currentTimeMillis()
        g.computers.refresh()
        kotlinx.coroutines.withTimeoutOrNull(4_000) {
            g.computers.states.first { m -> m.values.all { it.updatedAt >= asked } }
        }
    }) {
    LargeTitleScreen(
        title = stringResource(R.string.player_title),
        subtitle = stringResource(R.string.player_subtitle),
        bottomSpace = FloatingBarSpace,
    ) {
        item(key = "open") {
            Card {
                OneRow(
                    title = stringResource(R.string.action_open_file),
                    summary = stringResource(R.string.open_file_summary),
                    leading = { IconBadge(Icons.Rounded.FolderOpen, Ddm.colors.accent) },
                    onClick = { open.launch(arrayOf("video/*", "audio/*")) },
                )
            }
        }
        if (!ready) {
            if (slowRead) item(key = "loading") { LoadingSection(Modifier.animateItem()) }
            return@LargeTitleScreen
        }
        val continuing = recent.filter { it.durationMs > 0 && it.positionMs in 5_000 until it.durationMs - 10_000 }
        if (continuing.isNotEmpty()) {
            item(key = "continue-h") { SectionHeader(stringResource(R.string.library_continue)) }
            // Where the person left off, as posters in a row: the next thing to play is one tap.
            item(key = "continue") {
                androidx.compose.foundation.lazy.LazyRow(
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp),
                    modifier = Modifier.animateItem(),
                ) {
                    items(continuing, key = { "p" + it.key }) { p ->
                        ContinueCard(
                            title = p.title,
                            at = stringResource(R.string.library_left_at, fmt.clock(p.positionMs), fmt.clock(p.durationMs)),
                            progress = p.positionMs.toFloat() / p.durationMs,
                            forgetLabel = stringResource(R.string.library_forget, p.title),
                            // Off the list at once: its place in the video is forgotten, the file stays.
                            onForget = { scope.launch { g.db.playback().forget(p.key) } },
                            onPlay = { PlayerActivity.play(context, Uri.parse(p.key), p.title) },
                        )
                    }
                }
            }
        }
        section("phone", phoneTitle, phone)
        section("torrents", torrentsTitle, fromTorrents)
        section("computers", computersTitle, fromComputers)
        if (fromComputers.isEmpty() && reaching) {
            item(key = "computers-loading") { LoadingSection(Modifier.animateItem(), rows = 2) }
        } else if (phone.isEmpty() && fromTorrents.isEmpty() && fromComputers.isEmpty() && continuing.isEmpty()) {
            item(key = "empty") { EmptyState(stringResource(R.string.library_empty_title), stringResource(R.string.library_empty_text), scene = ke.co.kavangi.dannex.ui.oneui.Scene.PLAY) }
        }
    }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.section(key: String, title: String, items: List<Playable>) {
    if (items.isEmpty()) return
    item(key = "$key-h") { SectionHeader(title) }
    itemsIndexed(items, key = { _, p -> p.key }) { i, p ->
        CardSegment(i, items.size, Modifier.animateItem()) {
            OneRow(
                title = p.title,
                titleMaxLines = 2,
                summary = p.summary,
                leading = { KindIcon(p.name) },
                trailing = {
                    androidx.compose.foundation.layout.Box(
                        Modifier.size(36.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Ddm.colors.accentSoft),
                        contentAlignment = androidx.compose.ui.Alignment.Center,
                    ) { Icon(Icons.Rounded.PlayArrow, contentDescription = null, tint = Ddm.colors.accent, modifier = Modifier.size(20.dp)) }
                },
                onClick = p.play,
            )
        }
    }
}


/**
 * Something the person was watching or listening to, as a poster: its kind's colour lit from
 * above, a play mark, its place as the comet along the bottom, its name and where it stopped.
 */
@androidx.compose.runtime.Composable
fun ContinueCard(title: String, at: String, progress: Float, forgetLabel: String, onForget: () -> Unit, onPlay: () -> Unit) {
    val c = Ddm.colors
    val (_, tint) = ke.co.kavangi.dannex.ui.phone.kindLook(title)
    androidx.compose.foundation.layout.Column(
        Modifier.width(176.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(20.dp)).background(c.card)
            .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onPlay),
    ) {
        androidx.compose.foundation.layout.Box(
            Modifier.fillMaxWidth().height(104.dp)
                .background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(tint.copy(alpha = 0.55f), c.sky))),
        ) {
            androidx.compose.foundation.layout.Box(
                Modifier.align(androidx.compose.ui.Alignment.Center).size(44.dp).clip(androidx.compose.foundation.shape.CircleShape).background(c.action),
                contentAlignment = androidx.compose.ui.Alignment.Center,
            ) { Icon(Icons.Rounded.PlayArrow, contentDescription = null, tint = c.onAction, modifier = Modifier.size(26.dp)) }
            IconButton(onClick = onForget, modifier = Modifier.align(androidx.compose.ui.Alignment.TopEnd)) {
                Icon(Icons.Rounded.Close, contentDescription = forgetLabel, tint = c.onSky)
            }
            ke.co.kavangi.dannex.ui.oneui.CometProgress(
                progress, ke.co.kavangi.dannex.ui.oneui.Flow.DONE,
                Modifier.align(androidx.compose.ui.Alignment.BottomCenter).padding(horizontal = 12.dp, vertical = 10.dp),
                height = 4.dp, track = c.onSky.copy(alpha = 0.2f),
            )
        }
        androidx.compose.foundation.layout.Column(Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                modifier = Modifier.height(40.dp))
            Text(at, style = Ddm.figures, maxLines = 1)
        }
    }
}

/** A section while it is read: its header's shape, then its rows' (a file's square, its name, its size). */
@Composable
internal fun LoadingSection(modifier: Modifier = Modifier, rows: Int = 3) {
    Waiting(modifier) {
        androidx.compose.foundation.layout.Box(Readable.padding(start = 28.dp, top = 28.dp, bottom = 10.dp)) {
            Bone(Modifier.width(96.dp).height(12.dp))
        }
        Card { repeat(rows) { i -> SkeletonFile(index = i) } }
    }
}
