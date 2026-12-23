package ke.co.kavangi.dannex.ui.phone

import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Look
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.ui.video.Pick
import ke.co.kavangi.dannex.video.Looked
import ke.co.kavangi.dannex.video.PageRef
import ke.co.kavangi.dannex.video.Streams
import ke.co.kavangi.dannex.video.VideoDesk
import ke.co.kavangi.dannex.video.VideoTransfers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import java.util.concurrent.ConcurrentHashMap

/**
 * The video pages among Add several's addresses (a video's, a post's, a stream's): looked at by
 * the phone itself, two at a time and each once, then saved with the usual choice, as one tap
 * on the video sheet saves it. A playlist or a channel isn't looked at here: it is opened on its
 * own to choose from it, never hundreds of downloads by surprise.
 */
class PageLooks(private val desk: VideoDesk) {
    private val known = ConcurrentHashMap<String, Looked>()
    private val asking = ConcurrentHashMap<String, Mutex>()
    private val turn = Semaphore(AT_ONCE)

    /** Whether the phone looks at [url] itself, instead of asking its server for a file. */
    fun takes(url: String): Boolean =
        Links.isHttp(url) && desk.canLook(url) && (VideoPages.isVideoPage(url) || VideoPages.isPostPage(url) || VideoPages.isListPage(url) || Streams.found(url) != null)

    /** What is known of [url] (one it [takes]) without looking. */
    fun first(url: String): Look = known[url]?.let { lookOf(url, it) } ?: Look(if (VideoPages.isListPage(url)) Look.State.LIST else Look.State.LOOKING, shown(url))

    suspend fun look(url: String): Look {
        val before = first(url)
        return if (before.state == Look.State.LOOKING) lookOf(url, looked(url)) else before
    }

    /** A failure that may pass by itself (no network, a slow or busy site), as its row says it: never one that won't (sign-in, protection, no video). */
    private fun passes(l: Looked) = l is Looked.Failed && VideoTransfers.problemOf(l.why).let { it == Problem.NETWORK || it == Problem.SITE_BUSY }

    /**
     * Who asks for the same page meanwhile waits for that answer, and holds no turn while waiting.
     * A failure that passes (no network, a busy site) isn't kept: the next look asks again.
     */
    private suspend fun looked(url: String): Looked = asking.getOrPut(url) { Mutex() }.withLock {
        known[url] ?: turn.withPermit { desk.look(PageRef(url)) }.also { if (!passes(it)) known[url] = it }
    }

    private fun lookOf(url: String, l: Looked): Look = when (l) {
        is Looked.Video -> pick(l).let { p ->
            val title = l.video.title.ifBlank { shown(url) }
            if (p.choice == null) Look(Look.State.BAD, title, problem = Problem.NO_JOIN) else Look(Look.State.VIDEO, title, sizeOf(p), live = l.video.live)
        }
        is Looked.Post -> l.videos.map(::pick).filter { it.choice != null }.let { picks ->
            when {
                picks.isEmpty() -> Look(Look.State.BAD, l.title.ifBlank { shown(url) }, problem = Problem.NO_VIDEO)
                picks.size == 1 -> Look(Look.State.VIDEO, picks[0].video.title.ifBlank { shown(url) }, sizeOf(picks[0]), live = picks[0].video.live)
                else -> Look(Look.State.VIDEO, l.title.ifBlank { shown(url) }, picks.sumOf { sizeOf(it).coerceAtLeast(0L) }.takeIf { s -> s > 0 } ?: -1L, count = picks.size)
            }
        }
        is Looked.Many -> Look(Look.State.LIST, l.list.title.ifBlank { shown(url) }, count = l.list.total.coerceAtLeast(0))
        is Looked.Failed -> Look(Look.State.BAD, shown(url), problem = VideoTransfers.problemOf(l.why), again = passes(l))
    }

    private fun pick(v: Looked.Video) = Pick(v.video, v.offer, desk.usual(v.video, v.offer), desk.usualSubtitles(v.video, v.offer)) { code -> desk.offer(v.video, code) }

    private fun sizeOf(p: Pick): Long = if (p.video.live) -1L else p.size.takeIf { it > 0 } ?: -1L

    /**
     * [url] saved with the usual choice (each of a post's videos) into [queue] and [folderUri]:
     * looked at first if it wasn't yet. Nothing for a list, or a page that showed no video.
     */
    suspend fun save(url: String, queue: Long, folderUri: String?, duplicates: Duplicates): List<Added> {
        if (VideoPages.isListPage(url)) return emptyList()
        val page = PageRef(url)
        val picks = when (val l = looked(url)) {
            is Looked.Video -> listOf(pick(l))
            is Looked.Post -> l.videos.map(::pick)
            is Looked.Many, is Looked.Failed -> return emptyList()
        }
        // A post's videos are named by their place: none is asked about.
        val each = if (picks.size > 1) Duplicates.RENAME else duplicates
        return picks.mapNotNull { p ->
            val c = p.choice ?: return@mapNotNull null
            desk.save(page, p.video, c, p.wanted(false) ?: return@mapNotNull null, folderUri, queue, duplicates = each)
        }
    }

    private companion object {
        /** Pages looked at at once: each look starts the page reader, which takes the phone's memory. */
        const val AT_ONCE = 2

        /** A page's address as a person reads it, while its title isn't known. */
        fun shown(url: String): String = url.substringAfter("://").removePrefix("www.").removePrefix("m.").trimEnd('/')
    }
}
