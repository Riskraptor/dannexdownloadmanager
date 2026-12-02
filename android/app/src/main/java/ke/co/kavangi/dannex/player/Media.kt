package ke.co.kavangi.dannex.player

import android.net.Uri
import androidx.core.net.toUri
import ke.co.kavangi.dannex.naming.MediaKinds

/**
 * What the player plays, by address:
 * - a file on the phone: `file://…` or `content://…`;
 * - a torrent's file while it downloads: `ddm-torrent://<info hash>/<file index>`;
 * - a finished download on a paired computer: `ddm-remote://<authority>/<download id>`
 *   (`GET /api/file/{id}` on that computer, android/HANDOFF.md).
 */
object Media {
    const val TORRENT = "ddm-torrent"
    const val REMOTE = "ddm-remote"

    fun torrent(hash: String, index: Int): Uri = "$TORRENT://$hash/$index".toUri()

    fun remote(computer: String, id: Long): Uri = "$REMOTE://$computer/$id".toUri()

    /** A played item: its address, its title, whether it is a video. */
    data class Item(val uri: Uri, val title: String, val name: String) {
        val video: Boolean get() = MediaKinds.isVideo(name) || !MediaKinds.isAudio(name)
    }
}

/**
 * The next episode after [current] among [names] (a folder's or a torrent's files): the next
 * playable file in natural order ("Episode 2" before "Episode 10"), the same kind of file.
 */
object Episodes {
    fun next(current: String, names: List<String>): String? {
        val playable = names.filter { MediaKinds.isPlayable(it) && MediaKinds.isVideo(it) == MediaKinds.isVideo(current) }
            .sortedWith(::natural)
        val at = playable.indexOf(current)
        return if (at >= 0) playable.getOrNull(at + 1) else null
    }

    /** Names compared with their numbers as numbers. */
    fun natural(a: String, b: String): Int {
        val ra = Regex("""\d+|\D+""").findAll(a.lowercase()).map { it.value }.toList()
        val rb = Regex("""\d+|\D+""").findAll(b.lowercase()).map { it.value }.toList()
        for (i in 0 until minOf(ra.size, rb.size)) {
            val x = ra[i]
            val y = rb[i]
            val c = if (x[0].isDigit() && y[0].isDigit()) {
                x.trimStart('0').length.compareTo(y.trimStart('0').length).takeIf { it != 0 }
                    ?: x.trimStart('0').compareTo(y.trimStart('0'))
            } else {
                x.compareTo(y)
            }
            if (c != 0) return c
        }
        return ra.size.compareTo(rb.size)
    }
}

/**
 * Subtitles beside a video: `Movie.srt`, `Movie.en.srt`, `Movie.eng.forced.vtt`… the chosen
 * language first, then the others by name.
 */
object Subtitles {
    data class Found(val name: String, val language: String?, val mime: String)

    fun find(video: String, names: List<String>, preferred: String): List<Found> {
        val stem = video.substringBeforeLast('.').lowercase()
        return names.filter { MediaKinds.isSubtitle(it) }
            .filter { val s = it.substringBeforeLast('.').lowercase(); s == stem || s.startsWith("$stem.") || s.startsWith("$stem ") || s.startsWith("${stem}_") }
            .map { n ->
                val tag = n.substringBeforeLast('.').substring(stem.length).trim('.', '_', '-', ' ').split('.', '_', '-', ' ')
                    .firstOrNull { it.length in 2..3 && it.all(Char::isLetter) }?.lowercase()
                Found(n, tag?.let(::iso1), mimeOf(n))
            }
            .sortedWith(compareBy({ if (preferred.isNotEmpty() && it.language == preferred) 0 else 1 }, { it.name.lowercase() }))
    }

    /** ISO 639-2 codes (`eng`) as ISO 639-1 (`en`), as the phone names languages. */
    private fun iso1(tag: String): String = when (tag) {
        "eng" -> "en"; "fre", "fra" -> "fr"; "ger", "deu" -> "de"; "spa" -> "es"; "ara" -> "ar"; "swa" -> "sw"
        "por" -> "pt"; "ita" -> "it"; "rus" -> "ru"; "chi", "zho" -> "zh"; "jpn" -> "ja"; "kor" -> "ko"; "hin" -> "hi"
        "tur" -> "tr"; "dut", "nld" -> "nl"; "pol" -> "pl"
        else -> tag
    }

    fun mimeOf(name: String): String = when (MediaKinds.ext(name)) {
        "vtt" -> "text/vtt"
        "ass", "ssa" -> "text/x-ssa"
        "ttml" -> "application/ttml+xml"
        else -> "application/x-subrip"
    }
}
