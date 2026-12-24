package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.naming.Titles
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.StateFlow
import java.io.IOException
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

/** What a look at a page brought. */
sealed interface Looked {
    /** One video, and everything it can be saved as. */
    data class Video(val video: PageVideo, val offer: Offer) : Looked

    /** A post of several videos. */
    data class Post(val title: String, val site: String, val videos: List<Video>) : Looked

    /** A playlist, a channel, an album: entries to choose from. */
    data class Many(val list: PageList, val more: Boolean) : Looked

    /** Nothing, and why; [words]: the site's own, when it said more. */
    data class Failed(val why: Why, val words: String? = null) : Looked
}

/** A download to add: an address of its own, its page, and what it is made of. */
class NewVideo(
    val url: String,
    val page: PageRef,
    val title: String,
    val name: String,
    val wanted: Wanted,
    val folderUri: String?,
    val queueId: Long?,
    val startNow: Boolean,
    val duplicates: Duplicates?,
)

/**
 * Videos on the phone: pages looked at, what they offer, and the chosen ones saved as downloads
 * like any other ([VideoTransfers] fetches and puts them together).
 */
class VideoDesk(
    private val looker: Looker,
    private val tools: Tools,
    private val remembered: Remembered,
    private val quality: () -> VideoQuality,
    /** Whether this phone's player shows a picture of that kind, at that size, in HDR. */
    private val plays: (Codec.Family, Int, Int, Boolean) -> Boolean,
    private val phone: () -> Locale,
    private val adder: suspend (NewVideo) -> Added,
    private val clock: () -> Long = System::currentTimeMillis,
    /** A page was looked at with the reader (its own updates are looked for only when it is used). */
    private val used: () -> Unit = {},
    /** A page the reader couldn't make out: whether a newer one was found and is in place now. */
    private val renewed: suspend () -> Boolean = { false },
) {
    private class Fresh(val at: Long, val plan: Plan)

    /** Plans made while the sheet was open, for the downloads just added: nothing is looked up twice. */
    private val fresh = ConcurrentHashMap<String, Fresh>()

    val able: Tools.Able get() = tools.able

    /** How far the first use's unpacking is; null: nothing to wait for. */
    val unpacking: StateFlow<Float?> get() = tools.unpacking

    /** Whether the phone can look at [url] itself: any page with a web address, when it has what it takes. */
    fun canLook(url: String): Boolean = Address.valid(url) && (tools.able == Tools.Able.YES || Streams.found(url) != null)

    /** One look; where the reader couldn't make the page out and a newer reader is there, one more. */
    private suspend fun ask(page: PageRef, media: PageMedia?, from: Int = 1): PageAnswer = try {
        looker.look(page, media, from, from + Asks.PAGE - 1).also { if (media == null) used() }
    } catch (e: LookFailed) {
        if (media != null || e.why != Why.OTHER && e.why != Why.NONE || !renewed()) throw e
        looker.look(page, null, from, from + Asks.PAGE - 1)
    }

    suspend fun look(page: PageRef, media: PageMedia? = null, from: Int = 1): Looked = try {
        when (val a = ask(page, media, from)) {
            is PageAnswer.One -> one(a.video)
            is PageAnswer.Several -> Looked.Post(a.title, a.site, a.videos.filter { it.formats.isNotEmpty() }.map { Looked.Video(it, offer(it)) })
            is PageAnswer.Many -> {
                val n = a.list.entries.size
                Looked.Many(a.list, more = n >= Asks.PAGE && from + n <= Asks.MAX_ENTRIES && (a.list.total < 0 || from - 1 + n < a.list.total))
            }
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: LookFailed) {
        Looked.Failed(e.why, e.words)
    } catch (e: Refused) {
        Looked.Failed(if (e.status == 404 || e.status == 410) Why.GONE else Why.SIGN_IN)
    } catch (_: IOException) {
        Looked.Failed(Why.NETWORK)
    }

    private fun one(v: PageVideo): Looked {
        val offer = offer(v)
        return when {
            !offer.empty -> Looked.Video(v, offer)
            offer.protectedMedia -> Looked.Failed(Why.PROTECTED)
            v.upcoming -> Looked.Failed(Why.NOT_YET)
            else -> Looked.Failed(Why.NONE)
        }
    }

    /** What [v] can be saved as, its sound in [language] (null: the original's). */
    fun offer(v: PageVideo, language: String? = null): Offer = Offers.of(v, phone(), language, plays)

    /** The choice one tap takes: the last for this site, else Settings' quality, else the best this phone shows up to 1080p. */
    fun usual(v: PageVideo, offer: Offer): Choice? {
        val q = quality()
        val last = remembered.of(v.site)
        fun sound() = offer.sounds.firstOrNull { it.trouble == null }
        return when {
            last != null && last.kind == Wanted.SOUND && offer.sounds.isNotEmpty() -> offer.sounds.firstOrNull { it.ext == last.ext } ?: sound()
            last != null && offer.videos.isNotEmpty() -> offer.at(last.lines)
            q == VideoQuality.MP3 || q == VideoQuality.AUDIO -> sound()
            else -> offer.at(lines(q))
        } ?: offer.at(0) ?: sound()
    }

    /** The subtitles ticked to begin with: the last for this site that this video has too. */
    fun usualSubtitles(v: PageVideo, offer: Offer): List<String> {
        val last = remembered.of(v.site)?.subtitles.orEmpty()
        return last.mapNotNull { k -> offer.subtitles.firstOrNull { it.key == k }?.key }
    }

    /** What a list's videos are saved as to begin with. */
    fun usualFor(site: String): LastChoice = remembered.of(site) ?: when (val q = quality()) {
        VideoQuality.MP3, VideoQuality.AUDIO -> LastChoice(Wanted.SOUND)
        else -> LastChoice(Wanted.VIDEO, lines(q))
    }

    private fun lines(q: VideoQuality) = when (q) {
        VideoQuality.BEST -> 0
        VideoQuality.Q720 -> 720
        VideoQuality.Q480 -> 480
        else -> 1080
    }

    /** Save [c] of [v] from [page], as [w] says. */
    suspend fun save(
        page: PageRef, v: PageVideo, c: Choice, w: Wanted, folderUri: String? = null, queueId: Long? = null, startNow: Boolean = true, duplicates: Duplicates? = null,
    ): Added {
        // What the browser found was asked for with its own cookies there; a page's only when the person said so.
        val signed = w.signedIn || v.found != null
        val full = w.copy(privately = page.privately, found = v.found?.kind?.name, headers = v.found?.headers.orEmpty())
        val url = address(v.found?.url ?: page.url, full)
        fresh.entries.removeAll { clock() - it.value.at > FRESH_MS }
        fresh[url] = Fresh(clock(), Planner.plan(v, c, full, page.url, page.cookies.takeIf { signed }, clock()))
        val added = adder(NewVideo(url, if (signed) page else page.copy(cookies = null), v.title, name(v.title, page.url, c.ext, v.item), full, folderUri, queueId, startNow, duplicates))
        if (added is Added.New && !page.privately && !w.part) remembered.keep(v.site, LastChoice(full.kind, full.lines, full.ext, full.subtitles, clock()))
        if (added !is Added.New) fresh.remove(url)
        return added
    }

    /** Save one entry of a list: what it is made of is looked up when its turn comes. */
    suspend fun save(page: PageRef, e: ListEntry, choice: LastChoice, number: Int = 0, folderUri: String? = null, queueId: Long? = null, startNow: Boolean = true, duplicates: Duplicates? = null): Added {
        val sound = choice.kind == Wanted.SOUND
        val w = Wanted(choice.kind, choice.lines, ext = choice.ext.takeIf { sound }.orEmpty(), subtitles = choice.subtitles, signedIn = page.cookies != null, privately = page.privately)
        val title = if (number > 0) "%02d %s".format(Locale.ROOT, number, e.title) else e.title
        val ext = if (sound) choice.ext.ifEmpty { "m4a" } else "mp4"
        // (A list may name videos of other sites: they get none of this one's cookies.)
        val from = PageRef(e.url, e.title, page.cookies?.takeIf { SiteCookies.goWith(page.url, e.url) }, page.userAgent, page.url, page.privately)
        return adder(NewVideo(address(e.url, w), from, e.title, name(title, e.url, ext, 0), w, folderUri, queueId, startNow, duplicates ?: Duplicates.RENAME))
    }

    /** The sites videos were saved from since [since] (0: ever) are forgotten. */
    fun forget(since: Long) = remembered.forget(since)

    fun remember(site: String, choice: LastChoice, privately: Boolean = false) {
        if (!privately) remembered.keep(site, choice.copy(at = clock()))
    }

    /** The plan made for the download at [url] a moment ago, once. */
    internal fun take(url: String): Plan? = fresh.remove(url)?.takeIf { clock() - it.at < FRESH_MS }?.plan

    /**
     * The streams of what [w] asked for, looked up at [page] now: by itself when a download
     * starts, and again when its addresses ran out. [address]: the download's own, for what was
     * found in a page.
     */
    suspend fun plan(page: PageRef, w: Wanted, address: String): Plan {
        val media = w.found?.let { kind -> PageMedia(plain(address), PageMedia.Kind.entries.firstOrNull { it.name == kind } ?: PageMedia.Kind.FILE, title = page.title, headers = w.headers) }
        val v = when (val a = ask(page, media)) {
            is PageAnswer.One -> a.video
            is PageAnswer.Several -> a.videos.firstOrNull { it.item == w.item } ?: a.videos.firstOrNull() ?: throw LookFailed(Why.GONE)
            is PageAnswer.Many -> throw LookFailed(Why.NONE)
        }
        val offer = offer(v, w.language)
        val c = Planner.choose(offer, w) ?: throw LookFailed(if (offer.protectedMedia) Why.PROTECTED else if (v.upcoming) Why.NOT_YET else if (offer.videos.isNotEmpty()) Why.CANT_JOIN else Why.GONE)
        return Planner.plan(v, c, w, page.url, page.cookies.takeIf { w.signedIn || w.found != null }, clock())
    }

    companion object {
        /** Sites' addresses for their media last hours; a sheet left open longer looks again. */
        private const val FRESH_MS = 60L * 60 * 1000

        private val MARK = Regex("[#&]ddm-[A-Za-z0-9.-]*$")

        /** A download's address without the mark that tells its qualities apart: the page's (or the stream's) own. */
        fun plain(address: String): String = address.replace(MARK, "")
    }

    /** [title] as a file name, readable, with [ext]; a post's videos by their place. */
    private fun name(title: String, page: String, ext: String, item: Int): String {
        val stem = Titles.niceTitle(title, page)
        return ke.co.kavangi.dannex.naming.Naming.clamp(if (item > 0) "$stem $item.$ext" else "$stem.$ext", 200)
    }

    /** A download's own address: its page's, and which of its qualities (two of one video are two downloads). */
    private fun address(page: String, w: Wanted): String {
        val mark = buildString {
            append("ddm-").append(if (w.kind == Wanted.SOUND) "a${w.ext}" else "v${w.lines}${if (w.hdr) "h" else ""}${w.ext}")
            w.language?.let { append('-').append(it.filter { c -> c.isLetterOrDigit() }) }
            if (w.part) append("-").append(w.from).append("-").append(w.to)
            if (w.item > 0) append("-n").append(w.item)
        }
        return page + (if ('#' in page) "&" else "#") + mark
    }
}
