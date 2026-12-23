package ke.co.kavangi.dannex.ui.phone

import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FileOpen
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Upload
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.readAtMost
import ke.co.kavangi.dannex.data.ClipKinds
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.naming.ClipCatch
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.share.Payload
import ke.co.kavangi.dannex.share.Sender
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.share.NameTakenChoice
import ke.co.kavangi.dannex.ui.share.QualityList
import ke.co.kavangi.dannex.ui.share.SentCard
import ke.co.kavangi.dannex.ui.share.TargetList
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.VideoSheet
import ke.co.kavangi.dannex.video.PageRef
import ke.co.kavangi.dannex.video.Streams
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Add a download: a link or a magnet link (filled from the clipboard), or a .torrent file. */
@Composable
fun AddSheet(
    onDismiss: () -> Unit,
    openTorrent: (String) -> Unit,
    initialTarget: String? = null,
    openSend: (() -> Unit)? = null,
    openSeveral: (() -> Unit)? = null,
) {
    val g = rememberGraph()
    val context = LocalContext.current
    val fmt = rememberFormats()
    val scope = rememberCoroutineScope()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    var link by remember { mutableStateOf("") }
    var torrent by remember { mutableStateOf<Pair<String, ByteArray>?>(null) }
    var target by remember {
        mutableStateOf(initialTarget ?: settings.shareTarget.takeIf { t -> t == ShareTarget.PHONE || computers.any { it.caSha256 == t } } ?: ShareTarget.PHONE)
    }
    var busy by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<Sent?>(null) }
    var always by remember { mutableStateOf(false) }
    // The queue it waits in: Settings' choice until another is picked here.
    val queues by g.queues.list.collectAsStateWithLifecycle()
    var queue by rememberSaveable { mutableLongStateOf(settings.newQueue.toLong()) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    val sender = remember { Sender(g) }

    // A link on the clipboard is what the person most likely came to add (unless Settings →
    // Clipboard and sharing says not to look, or not for its kind).
    LaunchedEffect(Unit) {
        if (!settings.clipboardCatch) return@LaunchedEffect
        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
        val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
        Links.pick(null, text, null)?.takeIf { worthOffering(it, settings) }?.let { link = it }
    }

    // "Ask each time" (Settings → Folders): this download's folder, picked here.
    var folder by remember { mutableStateOf<Pair<String, String>?>(null) }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        val label = androidx.documentfile.provider.DocumentFile.fromTreeUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty()
        folder = uri.toString() to label
    }

    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            // A cloud app's file comes over the network: never read on the screen's thread.
            val bytes = withContext(Dispatchers.IO) {
                runCatching { context.contentResolver.openInputStream(uri)?.use { s -> s.readAtMost(RemoteClient.MAX_TORRENT) } }.getOrNull()
            }
            if (bytes != null && bytes.size <= RemoteClient.MAX_TORRENT) {
                val name = uri.lastPathSegment?.substringAfterLast('/') ?: "download.torrent"
                torrent = name to bytes
                link = ""
            } else {
                result = Sent.Failed(ke.co.kavangi.dannex.remote.Failure.TOO_LARGE)
            }
        }
    }

    val asks = ke.co.kavangi.dannex.ui.rememberPhoneAsks()

    // A video's page (TikTok, YouTube…), a channel, a stream's list: not a file. The phone looks
    // at it and offers what it finds; one that can't (Android 6) leaves it to a computer.
    val address = link.trim()
    val videoPage = torrent == null && (VideoPages.isVideoPage(address) || VideoPages.isPostPage(address) || VideoPages.isListPage(address) || Streams.found(address) != null)
    val looks = videoPage && g.video.canLook(address)
    LaunchedEffect(videoPage, looks, computers.size) {
        if (videoPage && !looks && target == ShareTarget.PHONE) computers.firstOrNull()?.let { target = it.caSha256 }
    }
    // The page looked at here: its own sheet instead of this one.
    var look by remember { mutableStateOf<PageRef?>(null) }
    look?.let {
        VideoSheet(it, folderUri = folder?.first, onDismiss = onDismiss)
        return
    }

    fun go(quality: VideoQuality?, duplicates: Duplicates? = null) {
        val payload = torrent?.let { Payload(torrent = it.second, torrentName = it.first) } ?: Payload(text = link)
        busy = true
        result = null
        scope.launch {
            val r = if (target == ShareTarget.PHONE) sender.toPhone(payload, folder?.first, duplicates, queue)
            else sender.toComputer(target, payload, quality = quality?.wire ?: settings.videoQuality.wire.takeIf { it.isNotEmpty() })
            busy = false
            result = r
            if (always && quality != null) g.settings.setVideoQuality(quality)
            when (r) {
                is Sent.OnPhone -> {
                    if (r.hash != null) openTorrent(r.hash)
                    onDismiss()
                }
                is Sent.OnComputer, is Sent.Waiting, is Sent.Skipped -> {
                    delay(1_200)
                    onDismiss()
                }
                else -> Unit
            }
        }
    }

    fun send(quality: VideoQuality? = null) {
        when {
            target != ShareTarget.PHONE -> go(quality)
            looks -> look = PageRef(address)
            else -> asks { go(quality) }
        }
    }

    Sheet(onDismiss) {
        Text(stringResource(R.string.add_title), style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = 24.dp))
        Spacer(Modifier.height(14.dp))
        if (result == Sent.NeedsQuality) {
            QualityList(always = always, onAlways = { always = it }) { q -> send(q) }
            return@Sheet
        }
        if (torrent != null) {
            Text(
                torrent!!.first,
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(horizontal = 24.dp),
            )
        } else {
            OutlinedTextField(
                value = link,
                onValueChange = { link = it },
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("add-link"),
                placeholder = { Text(stringResource(R.string.add_link_hint)) },
                label = { Text(stringResource(R.string.add_link_label)) },
                singleLine = true,
                shape = MaterialTheme.shapes.medium,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { if (Links.pick(null, link, null) != null) send() }),
                trailingIcon = {
                    IconButton(onClick = {
                        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                        clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()?.let { link = it.trim() }
                    }) { Icon(Icons.Rounded.ContentPaste, contentDescription = stringResource(R.string.action_paste)) }
                },
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Ddm.colors.accent,
                    unfocusedBorderColor = Ddm.colors.divider,
                    cursorColor = Ddm.colors.accent,
                    focusedLabelColor = Ddm.colors.accent,
                ),
            )
        }
        Spacer(Modifier.height(10.dp))
        FlowRow(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SoftButton(stringResource(R.string.action_pick_torrent), icon = Icons.Rounded.FileOpen) {
                pick.launch(arrayOf("application/x-bittorrent", "application/octet-stream"))
            }
            if (openSend != null && computers.isNotEmpty()) {
                SoftButton(stringResource(R.string.action_send_files), icon = Icons.Rounded.Upload) {
                    onDismiss()
                    openSend()
                }
            }
            if (openSeveral != null) {
                SoftButton(stringResource(R.string.add_several_title), icon = Icons.AutoMirrored.Rounded.PlaylistAdd) {
                    onDismiss()
                    openSeveral()
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        Text(
            stringResource(R.string.add_where),
            style = MaterialTheme.typography.labelMedium,
            color = Ddm.colors.textSecondary,
            modifier = Modifier.padding(horizontal = 32.dp, vertical = 4.dp),
        )
        // What follows the link changes as it is typed (a video's page, a magnet, the folder):
        // its room grows softly and isn't given back, so the field being typed in doesn't bob
        // over the keyboard.
        androidx.compose.foundation.layout.Column(Modifier.fillMaxWidth().neverShrink().animateContentSize()) {
            TargetList(
                computers = computers.mapNotNull { states[it.caSha256] },
                selected = target,
                onSelect = { target = it },
                phoneEnabled = !videoPage || looks,
                phoneNote = if (looks) stringResource(R.string.video_phone_note) else if (videoPage) stringResource(R.string.share_video_on_computer) else null,
            )
            if (videoPage && !looks && computers.isEmpty()) {
                Text(
                    stringResource(R.string.share_needs_computer),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Ddm.colors.textSecondary,
                    modifier = Modifier.padding(horizontal = 32.dp, vertical = 8.dp),
                )
            }
            // A torrent has no queue and its own page; a file waits in one and is saved somewhere.
            if (target == ShareTarget.PHONE && torrent == null && !Links.isMagnet(link.trim())) {
                Spacer(Modifier.height(6.dp))
                Card {
                    NavRow(
                        stringResource(R.string.info_queue),
                        queues.firstOrNull { it.id == queue }?.let { q ->
                            listOfNotNull(q.label(context), g.queues.standing(q).takeIf { it !is Standing.Open }?.words(context, fmt, q.timed)).joinToString(" · ")
                        } ?: stringResource(R.string.queue_none),
                    ) { choosing = true }
                    if (settings.askFolder) {
                        Divider()
                        NavRow(stringResource(R.string.add_folder), folder?.second ?: stringResource(R.string.folder_use_default)) { pickFolder.launch(null) }
                    }
                }
            }
            // Any other page may have videos on it too: looked for when asked.
            if (target == ShareTarget.PHONE && torrent == null && !videoPage && ClipCatch.kindOf(address) == ClipKinds.PAGES && g.video.canLook(address)) {
                Spacer(Modifier.height(10.dp))
                SoftButton(stringResource(R.string.video_look_page), Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("add-look"), icon = Icons.Rounded.Search) { look = PageRef(address) }
            }
            result?.let {
                Spacer(Modifier.height(12.dp))
                if (it is Sent.NameTaken) {
                    NameTakenChoice(it) { d -> if (d == Duplicates.SKIP) onDismiss() else go(null, d) }
                } else {
                    SentCard(it)
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        val ready = (torrent != null || Links.pick(null, link, null) != null) && !(videoPage && !looks && target == ShareTarget.PHONE)
        PillButton(
            stringResource(if (busy) R.string.adding else R.string.action_download),
            Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("add-go"),
            enabled = ready && !busy,
            icon = Icons.Rounded.Download,
        ) { send() }
    }
    if (choosing) QueueChoice(listOf(queue), queues, { choosing = false }) { queue = it }
}
