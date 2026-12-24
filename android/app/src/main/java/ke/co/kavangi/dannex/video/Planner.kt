package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.SiteCookies

/** From what a page offers to what is fetched: the choice a person made, found again in a fresh look, and its streams. */
object Planner {
    /** What [c] of [video] is kept as in its download's row. */
    fun wanted(video: PageVideo, c: Choice, subtitles: List<String> = emptyList(), language: String? = null, fromMs: Long = 0, toMs: Long = 0, base: Wanted = Wanted()): Wanted {
        val size = if (fromMs > 0 || toMs > 0) partOf(c.size, video.seconds, fromMs, toMs) else c.size
        return base.copy(
            kind = if (c.video) Wanted.VIDEO else Wanted.SOUND, lines = c.lines, hdr = c.hdr, ext = c.ext, main = c.main.id, sound = c.sound?.id, language = language,
            subtitles = subtitles, from = fromMs, to = toMs, item = video.item, live = video.live, size = size, about = c.about || fromMs > 0 || toMs > 0,
        )
    }

    /** About how large the stretch is of a file of [size] bytes playing [seconds]. */
    fun partOf(size: Long, seconds: Double, fromMs: Long, toMs: Long): Long {
        if (size <= 0 || seconds <= 0) return 0
        val end = if (toMs > 0) minOf(toMs / 1000.0, seconds) else seconds
        return (size * ((end - fromMs / 1000.0).coerceAtLeast(0.0) / seconds)).toLong()
    }

    /** The row of [offer] that is what [w] asked for: the same streams, else the same quality, else the nearest. */
    fun choose(offer: Offer, w: Wanted): Choice? {
        if (w.kind == Wanted.SOUND) {
            return offer.sounds.firstOrNull { it.main.id == w.main && (w.ext.isEmpty() || it.ext == w.ext) } ?: offer.sounds.firstOrNull { it.ext == w.ext } ?: offer.sounds.firstOrNull()
        }
        val fine = offer.videos.filter { it.trouble == null }
        fine.firstOrNull { w.main != null && it.main.id == w.main && it.sound?.id == w.sound }?.let { return it }
        val same = fine.filter { it.lines == w.lines && it.hdr == w.hdr }
        return same.firstOrNull { it.ext == w.ext } ?: same.firstOrNull() ?: offer.at(w.lines)
            // A site with sounds only (a podcast, a song) was asked for its best: the song it is.
            ?: if (offer.videos.isEmpty()) offer.sounds.firstOrNull() else null
    }

    /** [c]'s streams with their addresses of the moment. [cookies]: the person's own for [page]'s site, when they said so. */
    fun plan(video: PageVideo, c: Choice, w: Wanted, page: String, cookies: String? = null, now: Long = 0): Plan {
        fun source(f: PageFormat, role: String) = source(f, role, page, cookies, video.seconds)
        val sources = when {
            !c.video -> listOf(source(c.main, if (c.main.hasPicture) Source.BOTH else Source.SOUND))
            c.sound != null -> listOf(source(c.main, Source.PICTURE), source(c.sound, Source.SOUND))
            else -> listOf(source(c.main, if (c.main.sound == Codec.None) Source.PICTURE else Source.BOTH))
        }
        val subtitles = w.subtitles.mapNotNull { key -> Subtitles.pick(video.subtitles, key) }.distinct().mapNotNull { s ->
            val f = Subtitles.best(s.files) ?: return@mapNotNull null
            SubtitleSource(s.key, s.code, f.ext, f.url, f.headers, cookies?.takeIf { SiteCookies.goWith(page, f.url) })
        }
        return Plan(sources, c.ext, whole = c.whole && !w.part, title = video.title, seconds = video.seconds, subtitles = subtitles, at = now, live = video.live)
    }

    private fun source(f: PageFormat, role: String, page: String, cookies: String?, seconds: Double) = Source(
        way = if (f.hls) Source.LIST else if (f.dash) Source.PIECES else Source.FILE,
        url = f.url, headers = f.headers, cookies = f.cookies ?: cookies?.takeIf { SiteCookies.goWith(page, f.url) }, role = role, id = f.id,
        size = f.about(seconds), about = f.size <= 0, chunk = f.chunk, list = if (f.dash) pieces(f) else null, lines = f.lines,
        codec = (f.picture as? Codec.Named)?.name ?: (f.sound as? Codec.Named)?.name ?: "",
    )

    /** The pieces a page's stream was listed in: one without a length before the others is their header. */
    fun pieces(f: PageFormat): PieceList {
        val all = f.fragments
        val header = all.size > 1 && all[0].seconds <= 0 && all[1].seconds > 0
        val start = if (header) listOf(Piece(all[0].url, all[0].from, all[0].to)) else emptyList()
        val rest = if (header) all.drop(1) else all
        return PieceList(rest.mapIndexed { i, x -> Piece(x.url, x.from, x.to, (x.seconds * 1000).toLong(), start = if (header) 0 else -1, n = i.toLong()) }, start)
    }

    /** Whether stream [b], looked up again, is the one [a] was: what came of it is still good. */
    fun same(a: Source, b: Source): Boolean =
        a.way == b.way && a.role == b.role && a.id == b.id && a.codec == b.codec && a.lines == b.lines &&
            (a.about || b.about || a.size == b.size) && (a.list == null || b.list == null || a.list.pieces.size == b.list.pieces.size)

    /**
     * The pieces [from]..[to] (ms; 0: to the end) need. One more is taken before: a picture is
     * drawn from its last whole frame on.
     */
    fun crop(list: PieceList, from: Long, to: Long): PieceList {
        var at = 0L
        var first = -1
        var firstAt = 0L
        var last = list.pieces.lastIndex
        for ((i, p) in list.pieces.withIndex()) {
            val end = at + p.ms
            if (first < 0 && end > from) {
                first = i
                firstAt = at
            }
            if (to > 0 && at >= to) {
                last = i - 1
                break
            }
            at = end
        }
        if (first < 0) return list.copy(pieces = emptyList())
        if (first > 0 && list.pieces[first - 1].group == list.pieces[first].group) {
            first--
            firstAt -= list.pieces[first].ms
        }
        return list.copy(pieces = list.pieces.subList(first, maxOf(first, last) + 1).toList(), at = firstAt)
    }
}
