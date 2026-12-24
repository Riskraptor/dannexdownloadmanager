package ke.co.kavangi.dannex.video

import kotlinx.serialization.Serializable

/**
 * One piece of a stream: its address, the bytes of it that are the piece (all when [to] is -1),
 * how long it plays, its key when it is scrambled with one the site gives everybody (AES-128).
 */
@Serializable
data class Piece(
    val url: String,
    val from: Long = -1,
    val to: Long = -1,
    val ms: Long = 0,
    /** The key's address; null: not scrambled. */
    val key: String? = null,
    /** Its first block, in hex (a key is always given one here). */
    val iv: String? = null,
    /** Which of the stream's beginnings ([PieceList.starts]) comes before it; -1: none. */
    val start: Int = -1,
    /** A new one begins where the stream breaks off: its clock starts anew, its kind may change. */
    val group: Int = 0,
    /** Its number in the stream, the same each time a live list is read again. */
    val n: Long = 0,
)

/** A stream's pieces in order. */
@Serializable
data class PieceList(
    val pieces: List<Piece>,
    /** What an fMP4 (or WebM) stream's pieces are read with: its header, fetched once. */
    val starts: List<Piece> = emptyList(),
    /** The broadcast goes on: more pieces come. */
    val live: Boolean = false,
    /** How long a piece of it plays at most, in ms (how often a live list is worth asking again). */
    val target: Long = 6_000,
    /** Where its first piece begins in the whole video, in ms (only a part's pieces are listed). */
    val at: Long = 0,
) {
    val ms: Long get() = pieces.sumOf { it.ms }
}

/** One quality a stream's list offers. */
data class Variant(
    val url: String,
    val width: Int = 0,
    val height: Int = 0,
    val fps: Double = 0.0,
    /** Bits a second. */
    val rate: Long = 0,
    val codecs: List<String> = emptyList(),
    val hdr: Boolean = false,
    /** The list its sound comes in, when it isn't with the picture. */
    val sound: Rendition? = null,
) {
    /** What it is called (the 1080 of 1080p): its shorter side, as an upright video has it too. */
    val lines: Int get() = if (width > 0 && height > 0) minOf(width, height) else height
}

/** A sound (or subtitles) of its own beside the qualities. */
data class Rendition(val url: String?, val name: String, val language: String?, val original: Boolean, val channels: Int = 0)

sealed interface HlsList {
    /** The qualities of a stream, best last, and its sounds and subtitles. */
    data class Master(val variants: List<Variant>, val sounds: List<Rendition>, val subtitles: List<Rendition>, val protectedMedia: Boolean) : HlsList
    data class Media(val list: PieceList) : HlsList

    /** Encrypted with a protection system (DRM): never attempted. */
    data object Protected : HlsList
}

/**
 * HLS playlists (RFC 8216) read, as the desktop reads them (`crates/tools/src/direct/hls.rs`):
 * qualities and their sounds, or the pieces with their byte ranges, keys, headers and breaks.
 */
object Hls {
    /** More pieces than a week of live video: the rest are left. */
    const val MAX_PIECES = 200_000

    fun isPlaylist(text: String) = text.trimStart('\uFEFF', ' ', '\r', '\n').startsWith("#EXTM3U")

    /** [text], the list at [url], read; null when it is no playlist. */
    fun read(text: String, url: String): HlsList? {
        if (!isPlaylist(text)) return null
        val lines = text.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.toList()
        return if (lines.any { it.startsWith("#EXT-X-STREAM-INF") }) master(lines, url) else media(lines, url)
    }

    private fun master(lines: List<String>, url: String): HlsList {
        val sounds = mutableListOf<Pair<String, Rendition>>()
        val subtitles = mutableListOf<Rendition>()
        var protectedMedia = false
        for (l in lines) {
            if (l.startsWith("#EXT-X-SESSION-KEY:")) {
                val a = attributes(l.substringAfter(':'))
                if (!open(a["METHOD"])) protectedMedia = true
            }
            if (!l.startsWith("#EXT-X-MEDIA:")) continue
            val a = attributes(l.substringAfter(':'))
            val r = Rendition(
                a["URI"]?.let { Address.join(url, it) }, a["NAME"] ?: a["LANGUAGE"] ?: "", a["LANGUAGE"], a["DEFAULT"] == "YES",
                a["CHANNELS"]?.substringBefore('/')?.toIntOrNull() ?: 0,
            )
            when (a["TYPE"]) {
                "AUDIO" -> sounds += (a["GROUP-ID"] ?: "") to r
                "SUBTITLES" -> if (r.url != null) subtitles += r
            }
        }
        val variants = mutableListOf<Variant>()
        for ((i, l) in lines.withIndex()) {
            if (!l.startsWith("#EXT-X-STREAM-INF:")) continue
            val address = lines.drop(i + 1).firstOrNull { !it.startsWith("#") } ?: continue
            val a = attributes(l.substringAfter(':'))
            val size = a["RESOLUTION"]?.lowercase()?.split('x')
            val codecs = a["CODECS"]?.split(',')?.map { it.trim() }?.filter { it.isNotEmpty() }.orEmpty()
            val group = a["AUDIO"]?.let { g -> sounds.filter { it.first == g }.map { it.second } }.orEmpty()
            variants += Variant(
                url = Address.join(url, address), width = size?.getOrNull(0)?.toIntOrNull() ?: 0, height = size?.getOrNull(1)?.toIntOrNull() ?: 0,
                fps = a["FRAME-RATE"]?.toDoubleOrNull() ?: 0.0, rate = a["AVERAGE-BANDWIDTH"]?.toLongOrNull() ?: a["BANDWIDTH"]?.toLongOrNull() ?: 0,
                codecs = codecs, hdr = a["VIDEO-RANGE"].let { it == "PQ" || it == "HLG" },
                // A sound without an address is the one inside the variant itself.
                sound = (group.firstOrNull { it.original } ?: group.firstOrNull())?.takeIf { it.url != null },
            )
        }
        return HlsList.Master(variants.distinctBy { it.url }.sortedWith(compareBy({ it.height }, { it.rate })), sounds.map { it.second }.filter { it.url != null }, subtitles, protectedMedia)
    }

    private fun media(lines: List<String>, url: String): HlsList {
        val pieces = mutableListOf<Piece>()
        val starts = mutableListOf<Piece>()
        var n = 0L
        var ms = 0L
        var target = 6_000L
        var range: Pair<Long, Long>? = null
        var rangeEnd = 0L
        var lastRanged: String? = null
        var key: String? = null
        var iv: String? = null
        var start = -1
        var group = 0
        var broken = false
        var ended = false
        for (l in lines) {
            when {
                l.startsWith("#EXT-X-MEDIA-SEQUENCE:") -> n = l.substringAfter(':').trim().toLongOrNull() ?: 0
                l.startsWith("#EXT-X-TARGETDURATION:") -> target = ((l.substringAfter(':').trim().toDoubleOrNull() ?: 6.0) * 1000).toLong().coerceIn(500, 60_000)
                l.startsWith("#EXTINF:") -> ms = ((l.substringAfter(':').substringBefore(',').trim().toDoubleOrNull() ?: 0.0) * 1000).toLong().coerceAtLeast(0)
                l.startsWith("#EXT-X-BYTERANGE:") -> {
                    val spec = l.substringAfter(':').trim()
                    val length = spec.substringBefore('@').toLongOrNull() ?: continue
                    // Without a place it follows on from the one before, in the same file.
                    range = (spec.substringAfter('@', "").toLongOrNull() ?: -1L) to length
                }
                l == "#EXT-X-DISCONTINUITY" -> broken = true
                l.startsWith("#EXT-X-KEY:") -> {
                    val a = attributes(l.substringAfter(':'))
                    if (!open(a["METHOD"]) || (a["KEYFORMAT"] ?: "identity") != "identity") return HlsList.Protected
                    if (a["METHOD"] == "AES-128") {
                        key = a["URI"]?.let { Address.join(url, it) } ?: return HlsList.Protected
                        iv = a["IV"]?.lowercase()?.removePrefix("0x")?.padStart(32, '0')?.takeLast(32)
                    } else {
                        key = null
                        iv = null
                    }
                }
                l.startsWith("#EXT-X-MAP:") -> {
                    val a = attributes(l.substringAfter(':'))
                    val address = a["URI"]?.let { Address.join(url, it) } ?: continue
                    val r = a["BYTERANGE"]?.let { b -> (b.substringAfter('@', "0").toLongOrNull() ?: 0L) to (b.substringBefore('@').toLongOrNull() ?: 0L) }
                    val map = Piece(address, r?.first ?: -1, r?.let { it.first + it.second - 1 } ?: -1, key = key, iv = iv ?: if (key != null) ivOf(n) else null)
                    val at = starts.indexOfFirst { it.url == map.url && it.from == map.from && it.to == map.to }
                    val now = if (at >= 0) at else starts.size.also { starts += map }
                    // Another header: what follows is read anew with it.
                    if (start >= 0 && now != start) broken = true
                    start = now
                }
                l == "#EXT-X-ENDLIST" -> ended = true
                // Only the list's own pieces: a low-delay stream's parts are within them.
                l.startsWith("#") -> Unit
                else -> {
                    if (pieces.size >= MAX_PIECES) break
                    val address = Address.join(url, l)
                    var from = -1L
                    var to = -1L
                    range?.let { (at, length) ->
                        from = if (at >= 0) at else if (lastRanged == address) rangeEnd else 0
                        to = from + length - 1
                        rangeEnd = to + 1
                        lastRanged = address
                    }
                    if (broken && pieces.isNotEmpty()) group++
                    broken = false
                    pieces += Piece(address, from, to, ms, key, if (key != null) iv ?: ivOf(n) else null, start, group, n)
                    n++
                    ms = 0
                    range = null
                }
            }
        }
        return HlsList.Media(PieceList(pieces, starts, live = !ended, target = target))
    }

    private fun open(method: String?) = method == null || method == "NONE" || method == "AES-128"

    /** The first block a piece is scrambled with when its list names none: its number. */
    internal fun ivOf(n: Long): String = java.lang.Long.toHexString(n).padStart(32, '0')

    /** `A=1,B="x,y",C=Z` as pairs, quotes off. */
    internal fun attributes(s: String): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        var i = 0
        while (i < s.length) {
            val eq = s.indexOf('=', i)
            if (eq < 0) break
            val name = s.substring(i, eq).trim().trimStart(',').trim()
            val value: String
            if (eq + 1 < s.length && s[eq + 1] == '"') {
                val end = s.indexOf('"', eq + 2).let { if (it < 0) s.length else it }
                value = s.substring(eq + 2, end)
                i = s.indexOf(',', end).let { if (it < 0) s.length else it + 1 }
            } else {
                val end = s.indexOf(',', eq + 1).let { if (it < 0) s.length else it }
                value = s.substring(eq + 1, end).trim()
                i = end + 1
            }
            if (name.isNotEmpty()) out[name] = value
        }
        return out
    }
}
