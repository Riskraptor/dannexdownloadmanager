package ke.co.kavangi.dannex.ui.video

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.share.Payload
import ke.co.kavangi.dannex.share.Sender
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.phone.QueueRow
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.rememberPhoneAsks
import ke.co.kavangi.dannex.ui.share.NameTakenChoice
import ke.co.kavangi.dannex.ui.share.QualityList
import ke.co.kavangi.dannex.ui.share.SentCard
import ke.co.kavangi.dannex.video.Choice
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageRef
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * A video's page, or a stream found in a page, as choices to save: its qualities, its sound
 * alone, its subtitles, a part of it; a playlist's or a channel's videos to tick. The browser,
 * the share sheet and Add a download all open this one.
 */
@Composable
fun VideoSheet(page: PageRef, media: PageMedia? = null, onDismiss: () -> Unit) = VideoSheet(page, media, folderUri = null, onDismiss = onDismiss)

/** As above, saving in [folderUri] (a folder just picked), waiting in [queue] (Settings' choice when null) unless another is chosen here. */
@Composable
fun VideoSheet(page: PageRef, media: PageMedia? = null, folderUri: String?, queue: Long? = null, onDismiss: () -> Unit) {
    val g = rememberGraph()
    val scope = rememberCoroutineScope()
    val asks = rememberPhoneAsks()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val unpacking by g.video.unpacking.collectAsStateWithLifecycle()
    val queues by g.queues.list.collectAsStateWithLifecycle()
    val chooser = remember(page.url, media?.url) {
        VideoChooser(g.video, scope, g.scope, page, media, folderUri, { g.db.downloads().pages() }, queue ?: g.settings.flow.value.newQueue.toLong())
    }
    val away = remember(chooser) { Away(chooser, Sender(g), g.scope) }
    val pictures = remember { Pictures(g.downloads.web) }
    LaunchedEffect(chooser) { chooser.start() }
    // Added: said for a moment, then out of the way.
    val saved = chooser.show as? Show.Saved
    LaunchedEffect(saved, away.sent) {
        val done = saved != null || away.sent is Sent.OnComputer || away.sent is Sent.Waiting || away.sent is Sent.Skipped
        if (done) {
            delay(if (saved != null && saved.there > 0) 2_200 else 1_300)
            onDismiss()
        }
    }
    Sheet(onDismiss, scrolls = false) {
        CompositionLocalProvider(LocalPictures provides pictures::of) {
            VideoBody(
                chooser, unpacking, computers.mapNotNull { states[it.caSha256] }, away,
                queueRow = { QueueRow(queues, chooser.queue ?: Queues.NONE, g.queues::standing) { chooser.queue = it } },
                onSave = { asks(it) },
            )
        }
    }
}

/** What is sent to a computer instead: which one, and how it went. */
class Away(private val chooser: VideoChooser, private val sender: Sender?, private val scope: kotlinx.coroutines.CoroutineScope) {
    /** The phone, or a computer's id. */
    var target by mutableStateOf(ShareTarget.PHONE)
    var sent by mutableStateOf<Sent?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    private var last: String? = null

    /** Only the address goes, and the title: the computer looks at the page itself. */
    fun send(id: String, quality: VideoQuality?, url: String = chooser.page.url, title: String? = chooser.page.title) {
        if (busy || sender == null) return
        busy = true
        last = id
        scope.launch {
            sent = sender.toComputer(id, Payload(title = title, url = Links.pick(null, url, null) ?: url), quality = quality?.wire?.takeIf { it.isNotEmpty() })
            busy = false
        }
    }

    /** Which quality, asked by the computer: answered. */
    fun answer(q: VideoQuality) {
        sent = null
        last?.let { send(it, q) }
    }

    fun clear() {
        sent = null
    }

    companion object {
        /** [c] as a computer's DDM is told it. */
        fun quality(c: Choice?): VideoQuality = when {
            c == null -> VideoQuality.BEST
            !c.video -> VideoQuality.AUDIO
            c.lines > 1080 || c.lines == 0 -> VideoQuality.BEST
            c.lines > 720 -> VideoQuality.Q1080
            c.lines > 480 -> VideoQuality.Q720
            else -> VideoQuality.Q480
        }
    }
}

/** The sheet's content: one part for each thing it can show; [queueRow] where what is saved on the phone waits. */
@Composable
fun ColumnScope.VideoBody(
    chooser: VideoChooser, unpacking: Float?, computers: List<ComputerState>, away: Away, queueRow: (@Composable () -> Unit)? = null, onSave: (() -> Unit) -> Unit,
) {
    val sent = away.sent
    if (sent != null) {
        Scrolling {
            if (sent == Sent.NeedsQuality) QualityList(always = false, onAlways = {}) { away.answer(it) } else SentCard(sent)
            if (sent is Sent.Failed) Again { away.clear() }
            Spacer(Modifier.height(10.dp))
        }
        return
    }
    when (val s = chooser.show) {
        Show.Looking -> LookingPart(chooser, unpacking, computers, away)
        is Show.One -> OnePart(chooser, s.pick, computers, away, queueRow, onSave)
        is Show.Post -> PostPart(chooser, s, queueRow, onSave)
        is Show.Many -> ListPart(chooser, s.pick, queueRow, onSave)
        is Show.Failed -> FailedPart(chooser, s, computers, away)
        is Show.Unable -> UnablePart(s, computers, away)
        is Show.Taken -> Scrolling { NameTakenChoice(Sent.NameTaken(s.name, s.folder)) { chooser.answer(it) } }
        is Show.Saved -> SavedPart(s)
    }
}

/** A part short enough to scroll as a whole, over what stays under it. */
@Composable
internal fun ColumnScope.Scrolling(content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(bottom = 8.dp), content = content)
