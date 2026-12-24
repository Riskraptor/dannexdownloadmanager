package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageMedia.Kind

/** Something a page holds or asked for that can be saved. */
data class Find(
    val url: String,
    val kind: Kind,
    /** The name it would be saved under. */
    val name: String,
    val mime: String? = null,
    /** Its size in bytes; -1 until it is known. */
    val size: Long = -1,
    val seconds: Int? = null,
    val height: Int? = null,
    /** A picture of it the page itself shows. */
    val poster: String? = null,
    /** What the page sent with its own request for it. */
    val headers: Map<String, String> = emptyMap(),
    /** It is what a player in the page plays (these come first). */
    val playing: Boolean = false,
    /** Protected by the site (DRM): it plays here, and can't be saved. */
    val locked: Boolean = false,
    /** A broadcast that goes on. */
    val live: Boolean = false,
    /** Its size and length were asked for already. */
    val looked: Boolean = false,
    /** The order it was found in. */
    val order: Int = 0,
) {
    val key: String get() = Recognise.key(url)

    fun media(title: String?): PageMedia = PageMedia(url, kind, mime, size, title ?: name, headers)

    /** Never an address in a log or a crash report. */
    override fun toString(): String = "Find($kind)"
}

/**
 * What one page was seen to hold, filled from the page's requests (on the web view's own threads)
 * and from the page's script; read by the screen. Each thing once.
 */
class PageFinds(private val clock: () -> Long = System::currentTimeMillis) {
    private val finds = LinkedHashMap<String, Find>()
    private var order = 0
    private var lastStream: Pair<String, Long>? = null

    /** The page plays protected video (its player asked for keys). */
    @Volatile
    var locked = false
        private set

    /** A player of the page gets its video in pieces (Media Source). */
    @Volatile
    var pieces = false
        private set

    @Synchronized
    fun clear() {
        finds.clear()
        order = 0
        lastStream = null
        locked = false
        pieces = false
    }

    /** True when this is news. */
    @Synchronized
    fun lock(): Boolean = !locked.also { locked = true }

    @Synchronized
    fun piecesSeen(): Boolean = !pieces.also { pieces = true }

    /** A request the page made. True when the list changed. */
    @Synchronized
    fun request(url: String, headers: Map<String, String>, title: String?): Boolean {
        if (url.length > MAX_URL || Recognise.isPiece(url)) return false
        val player = Recognise.askedByPlayer(headers)
        val kind = Recognise.kind(url) ?: if (player) Kind.VIDEO else null
        // Pictures are listed only when a person asks for them.
        if (kind == null || kind == Kind.IMAGE) return false
        if (kind == Kind.STREAM && isVariant(url)) return false
        return put(Find(url, kind, Recognise.name(url, kind, null, title), headers = sent(headers), playing = player))
    }

    /** Something the page's script saw in its elements. True when the list changed. */
    @Synchronized
    fun element(seen: Seen): Boolean {
        val url = seen.url
        if (!Address.isWeb(url) || url.length > MAX_URL) return false
        if (!seen.playing && Recognise.isPiece(url)) return false
        val kind = Recognise.kind(url, seen.mime) ?: seen.kind ?: (if (seen.playing) Kind.VIDEO else return false)
        return put(
            Find(
                url, kind, Recognise.name(url, kind, seen.mime, seen.title), seen.mime, seconds = seen.seconds, height = seen.height,
                poster = seen.poster?.takeIf { Address.isWeb(it) && it.length <= MAX_URL }, playing = seen.playing,
            ),
        )
    }

    private fun put(f: Find): Boolean {
        val had = finds[f.key]
        if (had == null) {
            if (finds.size >= MAX) return false
            finds[f.key] = f.copy(order = order++)
            if (f.kind == Kind.STREAM) lastStream = f.url to clock()
            return true
        }
        val now = had.copy(
            mime = had.mime ?: f.mime,
            seconds = had.seconds ?: f.seconds,
            height = had.height ?: f.height,
            poster = had.poster ?: f.poster,
            headers = had.headers.ifEmpty { f.headers },
            playing = had.playing || f.playing,
        )
        finds[f.key] = now
        return now != had
    }

    /**
     * A stream's list asked for right after another one, in the same folder or below it: one of
     * its qualities, not another video. (The stream's own list tells for sure, once it is read.)
     */
    private fun isVariant(url: String): Boolean {
        val (first, at) = lastStream ?: return false
        if (Recognise.key(first) == Recognise.key(url)) return false
        val dir = first.substringBefore('?').substringBeforeLast('/') + "/"
        return clock() - at < VARIANT_MS && url.startsWith(dir)
    }

    /** What was learned by asking for [find]; [parts] are addresses that belong to it. */
    @Synchronized
    fun learned(find: Find, parts: List<String> = emptyList()): Boolean {
        if (find.key !in finds) return false
        finds[find.key] = find
        parts.map { Recognise.key(it) }.filter { it != find.key }.forEach { finds.remove(it) }
        return true
    }

    /** The finds as a person reads them: what plays first, then videos, sounds, subtitles, files. */
    @Synchronized
    fun list(): List<Find> = finds.values
        .map { if (locked && it.kind == Kind.STREAM) it.copy(locked = true) else it }
        .sortedWith(compareByDescending<Find> { it.playing }.thenBy { RANK.getValue(it.kind) }.thenBy { it.order })

    companion object {
        const val MAX = 400
        const val MAX_URL = 16_384
        private const val VARIANT_MS = 10_000L
        private val RANK = mapOf(Kind.STREAM to 0, Kind.VIDEO to 1, Kind.AUDIO to 2, Kind.SUBTITLES to 3, Kind.FILE to 4, Kind.IMAGE to 5)

        /** What of the page's request a later one needs, beyond its cookies, the browser's name and the page. */
        private val SENT = setOf("origin", "referer", "authorization")

        fun sent(headers: Map<String, String>): Map<String, String> = headers.filterKeys { it.lowercase() in SENT }
    }
}

/** What the page's script says it saw: an element's address and what it tells about itself. */
data class Seen(
    val url: String,
    val playing: Boolean = false,
    val mime: String? = null,
    val title: String? = null,
    val seconds: Int? = null,
    val height: Int? = null,
    val poster: String? = null,
    val kind: Kind? = null,
)

/** How many of the finds count: what a person would come for, and can have. */
fun List<Find>.worth(): Int = count { it.kind != Kind.SUBTITLES && it.kind != Kind.IMAGE && !it.locked }

/** Whether the page itself is offered as a video: it is a video's ([known]), or it plays one in [pieces] whose whole never shows. */
fun List<Find>.pageIsVideo(known: Boolean, pieces: Boolean): Boolean = known || (pieces && none { it.kind == Kind.STREAM || it.kind == Kind.VIDEO })

/**
 * The number a sheet's title says: what its list shows of [kinds] and can be saved, with the page's
 * own video when it is offered above the list ([band]). Subtitles and pictures count here.
 */
fun List<Find>.listed(kinds: Set<Kind>, band: Boolean): Int = count { it.kind in kinds && !it.locked } + if (band) 1 else 0

/** The number on the comet button: what a person would come for (no subtitles, no pictures). */
fun List<Find>.offered(known: Boolean, pieces: Boolean): Int = worth() + if (pageIsVideo(known, pieces)) 1 else 0
