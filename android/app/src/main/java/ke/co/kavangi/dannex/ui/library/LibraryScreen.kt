package ke.co.kavangi.dannex.ui.library

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FolderOpen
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
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.io.File
import kotlinx.coroutines.launch

private data class Playable(val key: String, val title: String, val name: String, val summary: String, val play: () -> Unit)

/** The Player tab: what can be played, wherever it is (this phone, a torrent coming in, a computer). */
@Composable
fun LibraryScreen(openTorrent: (String) -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val fmt = rememberFormats()
    val scope = rememberCoroutineScope()
    val downloads by g.downloads.items.collectAsStateWithLifecycle()
    val torrents by g.torrents.torrents.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    // Null until read: the list is laid out once with its Continue row, not pushed down by it.
    val recentOrNull by remember { g.db.playback().recent(8) }.collectAsStateWithLifecycle(null)
    val recent = recentOrNull.orEmpty()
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
        if (recentOrNull == null) return@LargeTitleScreen
        val continuing = recent.filter { it.durationMs > 0 && it.positionMs in 5_000 until it.durationMs - 10_000 }
        if (continuing.isNotEmpty()) {
            item(key = "continue-h") { SectionHeader(stringResource(R.string.library_continue)) }
            itemsIndexed(continuing, key = { _, p -> "p" + p.key }) { i, p ->
                CardSegment(i, continuing.size, Modifier.animateItem()) {
                    OneRow(
                        title = p.title,
                        titleMaxLines = 1,
                        summary = stringResource(R.string.library_left_at, fmt.clock(p.positionMs), fmt.clock(p.durationMs)),
                        leading = { KindIcon(p.title) },
                        // Off the list at once: its place in the video is forgotten, the file stays.
                        trailing = {
                            IconButton(onClick = { scope.launch { g.db.playback().forget(p.key) } }) {
                                Icon(Icons.Rounded.Close, contentDescription = stringResource(R.string.library_forget, p.title), tint = Ddm.colors.textSecondary)
                            }
                        },
                        onClick = { PlayerActivity.play(context, Uri.parse(p.key), p.title) },
                    )
                    Progress(p.positionMs.toFloat() / p.durationMs, Modifier.padding(start = 80.dp, end = 20.dp, bottom = 10.dp))
                }
            }
        }
        section("phone", phoneTitle, phone)
        section("torrents", torrentsTitle, fromTorrents)
        section("computers", computersTitle, fromComputers)
        if (phone.isEmpty() && fromTorrents.isEmpty() && fromComputers.isEmpty() && continuing.isEmpty()) {
            item(key = "empty") { EmptyState(stringResource(R.string.library_empty_title), stringResource(R.string.library_empty_text)) }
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
                onClick = p.play,
            )
        }
    }
}

