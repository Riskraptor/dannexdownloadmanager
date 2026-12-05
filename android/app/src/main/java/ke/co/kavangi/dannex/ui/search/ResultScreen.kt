package ke.co.kavangi.dannex.ui.search

import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.HitDetail
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.searchDetail
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.Skeleton
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch

/** A search result: its files, and where to get it (the computer, this phone, or watch now). */
@Composable
fun ResultScreen(computer: String, hash: String, onBack: () -> Unit, openTorrent: (String, Boolean) -> Unit) {
    val g = rememberGraph()
    val fmt = rememberFormats()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var detail by remember { mutableStateOf<HitDetail?>(null) }
    var failure by remember { mutableStateOf<Failure?>(null) }
    LaunchedEffect(hash) {
        val t = g.computers.target(computer)
        if (t == null) failure = Failure.NOT_PAIRED
        else when (val r = g.client.searchDetail(t, hash)) {
            is RemoteResult.Ok -> detail = r.value
            is RemoteResult.Err -> failure = r.failure
        }
    }
    val d = detail
    val magnet = d?.hit?.magnet ?: "magnet:?xt=urn:btih:$hash"
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val name = computers.firstOrNull { it.caSha256 == computer }?.name.orEmpty()
    val sent = stringResource(R.string.search_sent_to, name)
    val failed = stringResource(R.string.fail_could_not)
    // What came of "Download on <computer>": said on the screen, not only in a passing toast.
    var sentNote by remember { mutableStateOf<String?>(null) }
    LargeTitleScreen(
        title = d?.hit?.name ?: stringResource(R.string.search_result_title),
        subtitle = d?.hit?.let { h ->
            listOfNotNull(if (h.size > 0) fmt.size(h.size) else null, swarmText(h), h.added?.let { dateOf(it) }).joinToString(" · ")
        },
        navigation = { BackButton(onBack) },
    ) {
        if (d == null && failure == null) {
            item(key = "loading") { Card { Skeleton(); Skeleton() } }
            return@LargeTitleScreen
        }
        if (d == null) {
            item(key = "failed") { EmptyState(stringResource(R.string.search_failed_title), failureText(failure!!)) }
            return@LargeTitleScreen
        }
        item(key = "actions") {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton(stringResource(R.string.search_on_computer, name), Modifier.fillMaxWidth(), icon = Icons.Rounded.Computer) {
                    scope.launch {
                        val r = g.computers.add(computer, magnet)
                        val note = if (r is RemoteResult.Ok) sent else failed
                        sentNote = note
                        Toast.makeText(context, note, Toast.LENGTH_SHORT).show()
                    }
                }
                sentNote?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Ddm.colors.textSecondary) }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SoftButton(stringResource(R.string.search_on_phone), Modifier.weight(1f), icon = Icons.Rounded.PhoneAndroid) {
                        scope.launch { g.torrents.addMagnet(magnet)?.let { openTorrent(it, false) } }
                    }
                    if (d.files.isEmpty() || d.files.any { MediaKinds.isVideo(it.first) }) {
                        SoftButton(stringResource(R.string.search_watch_now), Modifier.weight(1f), icon = Icons.Rounded.PlayCircle) {
                            scope.launch { g.torrents.addMagnet(magnet)?.let { openTorrent(it, true) } }
                        }
                    }
                }
            }
        }
        // Found on the DHT: its peers come from there; its names checked against its hash, or not yet.
        item(key = "source") {
            Text(
                stringResource(if (d.verified) R.string.search_verified else R.string.search_not_verified) +
                    if (d.hit.files > d.files.size) " " + stringResource(R.string.search_files_shown, d.files.size, d.hit.files) else "",
                style = MaterialTheme.typography.bodySmall,
                color = Ddm.colors.textSecondary,
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 4.dp),
            )
        }
        if (d.files.isNotEmpty()) {
            item(key = "files-h") { SectionHeader(stringResource(R.string.search_files)) }
            itemsIndexed(d.files.take(200), key = { i, _ -> "f$i" }) { i, (path, size) ->
                CardSegment(i, minOf(d.files.size, 200)) {
                    OneRow(title = path, titleMaxLines = 2, summary = if (size > 0) fmt.size(size) else null, leading = { KindIcon(path) })
                }
            }
        }
        item(key = "hash") {
            Text(
                Links.magnetHash(magnet) ?: hash,
                style = MaterialTheme.typography.bodySmall,
                color = Ddm.colors.textSecondary,
                modifier = Modifier.padding(24.dp),
            )
        }
    }
}
