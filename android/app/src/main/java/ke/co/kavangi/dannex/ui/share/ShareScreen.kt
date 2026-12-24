package ke.co.kavangi.dannex.ui.share

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Upload
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.share.Payload
import ke.co.kavangi.dannex.share.PostTexts
import ke.co.kavangi.dannex.share.Sender
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.VideoSheet
import ke.co.kavangi.dannex.video.PageRef
import ke.co.kavangi.dannex.video.Streams
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The share sheet: what came, where it goes, how it went. */
@Composable
fun ShareScreen(payload: Payload?, onClose: () -> Unit, openApp: (torrent: String?, download: Long?) -> Unit, openPage: (String) -> Unit = {}) {
    val g = rememberGraph()
    val scope = rememberCoroutineScope()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val sender = remember { Sender(g) }
    val link = payload?.link
    // A social site's post (a Facebook post, an Instagram carousel, a post on X…): a computer's
    // DDM finds each photo and video in it.
    val post = link != null && VideoPages.isPostPage(link)
    val videoPage = link != null && !post && VideoPages.isVideoPage(link)
    // A video's page, a channel, a post, a stream's list: pages, not files. The phone looks at
    // them and offers what it finds (of a post, its videos); a computer's DDM too.
    val page = link != null && (videoPage || post || VideoPages.isListPage(link) || Streams.found(link) != null)
    val looks = page && g.video.canLook(link)
    val files = payload?.isFiles == true
    val phoneOk = payload != null && !files && (payload.torrent != null || (link != null && (!page || looks)))
    // Each kind of thing shared remembers its own place (a video page the computer, a file the phone…).
    val kind = when {
        files -> ShareTarget.KIND_FILES
        payload?.isTorrent == true -> ShareTarget.KIND_TORRENT
        page -> ShareTarget.KIND_VIDEO
        else -> ShareTarget.KIND_LINK
    }
    val remembered = settings.targetFor(kind).takeIf { t ->
        (t == ShareTarget.PHONE && phoneOk) || computers.any { it.caSha256 == t }
    }
    var target by remember(remembered, computers.size) {
        // A post's photos are for a computer, when there is one; everything else starts on the phone.
        val photos = post && !VideoPages.isVideoPage(link)
        mutableStateOf(remembered ?: if (phoneOk && !(photos && computers.isNotEmpty())) ShareTarget.PHONE else computers.firstOrNull()?.caSha256 ?: ShareTarget.PHONE)
    }
    var remember by remember { mutableStateOf(false) }
    var always by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<Sent?>(null) }
    // The quality it was last sent with: a post's Try again sends it as it was.
    var used by remember { mutableStateOf<VideoQuality?>(null) }
    val followed by g.postLooks.followed.collectAsStateWithLifecycle()
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    val context = androidx.compose.ui.platform.LocalContext.current
    // What came, as items: each shared file, or the link (a post's several media, later).
    val items = remember(payload) {
        when {
            payload == null -> emptyList()
            files -> {
                val fmt = ke.co.kavangi.dannex.core.Formats(context)
                payload.files.mapIndexed { i, u ->
                    val (name, size) = describeShared(context, u)
                    ShareItem("f$i", name, if (size > 0) fmt.size(size) else null, name)
                }
            }
            link != null -> listOf(linkItem(link, payload.title, payload.torrentName))
            payload.torrent != null -> listOf(ShareItem("link", payload.torrentName ?: "", null, payload.torrentName ?: "", torrent = true))
            else -> emptyList()
        }
    }
    var ticked by remember(items) { mutableStateOf(items.map { it.key }.toSet()) }
    fun awayAt(t: String) = t != ShareTarget.PHONE && states[t]?.let { ke.co.kavangi.dannex.ui.computers.awayNow(it) } == true

    val asks = ke.co.kavangi.dannex.ui.rememberPhoneAsks()

    // "Ask where to save each time" (Settings → Saving files) holds for a shared link too: its
    // folder is picked here, as in the add sheet (a torrent keeps the torrents' folder).
    val asksFolder = target == ShareTarget.PHONE && settings.askFolder && !files && payload?.torrent == null &&
        link != null && !Links.isMagnet(link.trim())
    var folder by remember { mutableStateOf<Pair<String, String>?>(null) }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        val label = androidx.documentfile.provider.DocumentFile.fromTreeUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty()
        folder = uri.toString() to label
    }

    fun go(quality: VideoQuality?, duplicates: ke.co.kavangi.dannex.data.Duplicates? = null) {
        if (payload == null || busy) return
        busy = true
        scope.launch {
            if (remember) g.settings.setTargetFor(kind, target)
            if (files) {
                val chosen = payload.files.filterIndexed { i, _ -> "f$i" in ticked }
                val n = g.uploads.send(target, chosen, fromShare = true)
                busy = false
                result = if (n > 0) Sent.OnComputer(computers.firstOrNull { it.caSha256 == target }?.name.orEmpty())
                else Sent.Failed(ke.co.kavangi.dannex.remote.Failure.OTHER)
                if (n > 0) {
                    delay(1_500)
                    onClose()
                }
                return@launch
            }
            if (always && quality != null && quality != VideoQuality.ON_COMPUTER) g.settings.setVideoQuality(quality)
            used = quality
            val r = if (target == ShareTarget.PHONE) sender.toPhone(payload, folder?.first?.takeIf { asksFolder }, duplicates)
            else sender.toComputer(target, payload, quality = (quality ?: settings.videoQuality).wire.takeIf { it.isNotEmpty() })
            busy = false
            result = r
            when (r) {
                // A post the computer looks up now: the sheet stays to say what it finds (PostResult).
                // A torrent it reads first, a magnet link for minutes: the sheet doesn't wait for it
                // (a notification says the end), unless it is known by now.
                is Sent.OnComputer -> if (r.look == null || r.torrent) {
                    delay(1_500)
                    if (r.look?.let { g.postLooks.followed.value[it]?.ended } != true) onClose()
                }
                is Sent.Waiting, is Sent.Skipped -> {
                    delay(1_500)
                    onClose()
                }
                is Sent.OnPhone -> {
                    delay(1_200)
                    if (r.hash != null) openApp(r.hash, null) else onClose()
                }
                else -> Unit
            }
        }
    }

    // The page looked at on the phone: the video sheet instead of this one, over the same app.
    var look by remember(payload) { mutableStateOf(false) }

    fun send(quality: VideoQuality? = null) {
        if (target == ShareTarget.PHONE && looks) {
            if (remember) scope.launch { g.settings.setTargetFor(kind, target) }
            look = true
        } else if (target == ShareTarget.PHONE && !files) {
            asks { go(quality) }
        } else {
            go(quality)
        }
    }
    if (look && link != null) {
        VideoSheet(PageRef(link, title = payload.title?.takeIf { it.isNotBlank() }), folderUri = folder?.first?.takeIf { asksFolder }, onDismiss = onClose)
        return
    }

    // A post's look-up while the sheet shows it: its end is said here, not in a notification
    // (one that ends while the sheet is away is). Found (what was found first is enough: the rest
    // is said in a notification), or no longer followed: the sheet closes.
    val away = (result as? Sent.OnComputer)?.look
    val lookedUp = away?.let { followed[it] }
    if (away != null) {
        LifecycleStartEffect(away) {
            g.postLooks.watch(away)
            onStopOrDispose { g.postLooks.unwatch(away) }
        }
    }
    LaunchedEffect(away, lookedUp == null, lookedUp?.ended, lookedUp?.answer?.state) {
        if (away == null) return@LaunchedEffect
        if (lookedUp == null || PostTexts.found(lookedUp.answer)) {
            delay(if (lookedUp == null) 1_500 else 1_800)
            onClose()
        }
    }

    // One tap: the remembered choice is used at once (unless this phone asks for a folder each time,
    // or a link a browser opened brought it: any web page may open one, so it waits for a tap).
    LaunchedEffect(remembered, payload) {
        // A computer that doesn't answer is said first (send when it's back, or cancel).
        val asked = remembered != null || (looks && computers.isEmpty())
        if (asked && payload != null && !payload.fromBrowser && result == null && !awayAt(target) && !asksFolder) send()
    }

    Box(
        Modifier
            .fillMaxSize()
            .background(Color(0x66000000))
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose)
            .testTag("share-scrim"),
        contentAlignment = Alignment.BottomCenter,
    ) {
        AnimatedVisibility(shown, enter = slideInVertically(tween(260)) { it / 3 } + fadeIn(tween(200))) {
            Column(
                Modifier
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(10.dp)
                    .widthIn(max = 560.dp)
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(28.dp))
                    .background(Ddm.colors.raised)
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                    // Its choices giving way to "Sending" and to the answer: it changes size softly.
                    .animateContentSize()
                    .verticalScroll(rememberScrollState())
                    .padding(vertical = 18.dp)
                    .testTag("share-sheet"),
            ) {
                Row(Modifier.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) {
                    Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(36.dp))
                    Spacer(Modifier.size(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(if (files) R.string.share_files_title else R.string.share_title), style = MaterialTheme.typography.titleMedium)
                        Text(
                            if (files) androidx.compose.ui.res.pluralStringResource(R.plurals.share_files_count, payload.files.size, payload.files.size)
                            else payload?.title?.takeIf { it.isNotBlank() } ?: payload?.torrentName ?: link ?: stringResource(R.string.fail_no_link),
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Spacer(Modifier.height(14.dp))
                if (result == null && !busy && items.isNotEmpty()) {
                    ShareItems(
                        items, ticked,
                        onTick = { k, on -> ticked = if (on) ticked + k else ticked - k },
                        title = if (files) null else stringResource(R.string.share_items_title),
                    )
                    Spacer(Modifier.height(12.dp))
                }
                val r = result
                when {
                    payload == null || (link == null && payload.torrent == null && !files) -> SentCard(Sent.Failed(Failure.NO_LINK))
                    files && computers.isEmpty() -> Text(
                        stringResource(R.string.send_needs_computer), style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(horizontal = 22.dp, vertical = 8.dp),
                    )
                    r == Sent.NeedsQuality -> QualityList(always, { always = it }) { q -> result = null; send(q) }
                    lookedUp != null && (lookedUp.ended || !lookedUp.torrent) -> PostResult(
                        lookedUp,
                        onRetry = { result = null; go(used) },
                        onOpen = PostTexts.page(lookedUp)?.let { l ->
                            {
                                runCatching {
                                    context.startActivity(
                                        android.content.Intent(android.content.Intent.ACTION_VIEW, l.toUri())
                                            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
                                    )
                                }
                            }
                        },
                    )
                    r is Sent.NameTaken -> NameTakenChoice(r) { d ->
                        if (d == ke.co.kavangi.dannex.data.Duplicates.SKIP) {
                            onClose()
                        } else {
                            result = null
                            go(used, d)
                        }
                    }
                    r != null -> {
                        SentCard(r)
                        if (r is Sent.Failed) {
                            Spacer(Modifier.height(12.dp))
                            SoftButton(stringResource(R.string.action_try_again), Modifier.padding(horizontal = 20.dp)) { result = null }
                        }
                    }
                    busy -> Unit
                    else -> {
                        if (computers.isEmpty() && !phoneOk) {
                            Text(stringResource(if (post) R.string.share_post_needs_computer else R.string.share_needs_computer), style = MaterialTheme.typography.bodyMedium,
                                modifier = Modifier.padding(horizontal = 22.dp, vertical = 8.dp))
                        } else {
                            TargetList(
                                computers = computers.mapNotNull { states[it.caSha256] },
                                selected = target,
                                onSelect = { target = it },
                                phoneEnabled = phoneOk,
                                phoneNote = when {
                                    looks && post && !VideoPages.isVideoPage(link.orEmpty()) -> stringResource(R.string.video_phone_note_post)
                                    looks -> stringResource(R.string.video_phone_note)
                                    post -> stringResource(R.string.share_post_on_computer)
                                    videoPage -> stringResource(R.string.share_video_on_computer)
                                    else -> null
                                },
                                phoneFolder = phoneFolder(items.firstOrNull()?.kindName, folder?.second, items.any { it.torrent }),
                                showPhone = !files,
                            )
                            if (asksFolder) {
                                Spacer(Modifier.height(6.dp))
                                ke.co.kavangi.dannex.ui.oneui.Card {
                                    ke.co.kavangi.dannex.ui.oneui.NavRow(
                                        stringResource(R.string.add_folder),
                                        folder?.second ?: stringResource(R.string.folder_use_default),
                                    ) { pickFolder.launch(null) }
                                }
                            }
                            val away = awayAt(target)
                            if (away) AwayNote(computers.firstOrNull { it.caSha256 == target }?.name.orEmpty())
                            Row(
                                Modifier.fillMaxWidth().clickable { remember = !remember }.padding(horizontal = 12.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Checkbox(
                                    checked = remember,
                                    onCheckedChange = { remember = it },
                                    colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
                                )
                                Text(stringResource(R.string.share_remember), style = MaterialTheme.typography.bodyMedium)
                            }
                            PillButton(
                                when {
                                    away -> stringResource(R.string.action_send_when_back)
                                    ticked.size > 1 && files -> stringResource(R.string.action_send_all, ticked.size)
                                    ticked.size > 1 -> stringResource(R.string.action_download_all, ticked.size)
                                    files -> stringResource(R.string.action_send)
                                    else -> stringResource(R.string.action_download)
                                },
                                Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("share-go"),
                                enabled = !busy && ticked.isNotEmpty() && (target != ShareTarget.PHONE || phoneOk),
                                icon = if (files) Icons.Rounded.Upload else Icons.Rounded.Download,
                            ) { send() }
                        }
                    }
                }
                if (busy) {
                    ShareBusy(
                        when {
                            files -> stringResource(R.string.sending)
                            target == ShareTarget.PHONE -> stringResource(R.string.share_starting)
                            videoPage -> stringResource(R.string.share_looking, computers.firstOrNull { it.caSha256 == target }?.name.orEmpty())
                            post -> stringResource(R.string.post_looking, computers.firstOrNull { it.caSha256 == target }?.name.orEmpty())
                            else -> stringResource(R.string.sending)
                        },
                    )
                }
                Spacer(Modifier.height(8.dp))
                Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                    // A page rather than a file: it can be looked at here, and what it holds saved from it.
                    if (link != null && !files && !busy && result == null && payload.fromBrowser.not() && Links.isHttp(link)) {
                        Text(
                            stringResource(R.string.browser_open_here), color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge,
                            modifier = Modifier.weight(1f, fill = false).clip(RoundedCornerShape(20.dp)).clickable { openPage(link.trim()) }
                                .padding(horizontal = 4.dp, vertical = 14.dp).testTag("share-open-page"),
                        )
                        Spacer(Modifier.weight(0.01f))
                    }
                    Text(
                        stringResource(R.string.action_close),
                        color = Ddm.colors.accent,
                        style = MaterialTheme.typography.labelLarge,
                        modifier = Modifier.clip(RoundedCornerShape(20.dp)).clickable(onClick = onClose).padding(horizontal = 16.dp, vertical = 10.dp),
                    )
                }
            }
        }
    }
}

/** While it goes (the computer looks at the page, the phone starts it): what happens, the comet crossing under it. */
@Composable
internal fun ShareBusy(text: String) {
    Column(Modifier.padding(horizontal = 22.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = Ddm.colors.textSecondary,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        CometProgress(null, Flow.RUNNING, height = 4.dp)
    }
}
