package ke.co.kavangi.dannex.video

import okhttp3.OkHttpClient
import java.io.IOException

/**
 * Subtitles beside a video as every player reads them (SubRip, `.srt`): taken as the site has
 * them, or made from WebVTT without its colours, places and the doubled lines of captions that
 * roll up.
 */
object Subtitles {
    /** The most a file of subtitles may be. */
    const val MAX = 8 * 1024 * 1024

    private val KINDS = listOf("srt", "vtt")

    /** The file to take of those a site has: one that can become SubRip. */
    fun best(files: List<PageSubtitle.File>): PageSubtitle.File? = KINDS.firstNotNullOfOrNull { k -> files.firstOrNull { it.ext.equals(k, true) && !it.protocol.contains("m3u8") } }
        ?: KINDS.firstNotNullOfOrNull { k -> files.firstOrNull { it.ext.equals(k, true) } }

    /**
     * Those of [all] kept as [key] ([PageSubtitle.key]); for a whole list's videos, whose codes
     * differ, the same language: written by people first, then the automatic ones.
     */
    fun pick(all: List<PageSubtitle>, key: String): PageSubtitle? {
        all.firstOrNull { it.key == key }?.let { return it }
        fun language(code: String) = code.removePrefix("auto:").substringBefore('-').substringBefore('_').lowercase()
        val same = all.filter { language(it.code) == language(key) && it.files.none { f -> "tlang=" in f.url } }
        return same.firstOrNull { !it.automatic } ?: same.firstOrNull { it.code.endsWith("-orig", true) } ?: same.firstOrNull()
    }

    private class Cue(val from: Long, val to: Long, val lines: List<String>)

    private val TIME = Regex("((?:\\d{1,3}:)?\\d{1,2}:\\d{2}[.,]\\d{1,3})\\s*-->\\s*((?:\\d{1,3}:)?\\d{1,2}:\\d{2}[.,]\\d{1,3})")
    private val TAG = Regex("<[^>\\n]*>")

    /** [text] as SubRip, only what is said between [from] and [to] (ms; 0: to the end), its clock starting there; null when there is nothing in it. */
    fun srt(text: String, from: Long = 0, to: Long = 0): String? {
        val cues = merged(read(text))
        val kept = cues.filter { it.to > from && (to <= 0 || it.from < to) }
        if (kept.isEmpty()) return null
        val out = StringBuilder()
        for ((i, c) in kept.withIndex()) {
            out.append(i + 1).append("\r\n")
            out.append(clock((c.from - from).coerceAtLeast(0))).append(" --> ").append(clock((if (to > 0) minOf(c.to, to) else c.to) - from)).append("\r\n")
            c.lines.forEach { out.append(it).append("\r\n") }
            out.append("\r\n")
        }
        return out.toString()
    }

    private fun read(text: String): List<Cue> {
        val lines = text.removePrefix("\uFEFF").replace("\r\n", "\n").replace('\r', '\n').split('\n')
        val out = mutableListOf<Cue>()
        var i = 0
        while (i < lines.size) {
            val m = TIME.find(lines[i])
            i++
            if (m == null) continue
            val said = mutableListOf<String>()
            while (i < lines.size && lines[i].isNotBlank() || i < lines.size && lines[i] == " ") {
                // A cue without a blank line before it.
                if (TIME.containsMatchIn(lines[i])) break
                plain(lines[i]).takeIf { it.isNotEmpty() }?.let(said::add)
                i++
            }
            val a = ms(m.groupValues[1])
            val b = ms(m.groupValues[2])
            if (b > a && said.isNotEmpty()) out += Cue(a, b, said)
        }
        return out
    }

    private fun plain(s: String) = s.replace(TAG, "").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&lrm;", "").replace("&rlm;", "")
        .replace('\u00a0', ' ').trim()

    /**
     * Captions that roll up say each line twice: once as it comes, again above the next. Each is
     * said once, for as long as it was on the screen first.
     */
    private fun merged(all: List<Cue>): List<Cue> {
        val out = mutableListOf<Cue>()
        var before: List<String> = emptyList()
        for (c in all) {
            val last = out.lastOrNull()
            val near = last != null && c.from - last.to < 200
            val fresh = if (near && before.isNotEmpty() && c.lines.size > 1 && c.lines.first() == before.last()) c.lines.drop(1) else c.lines
            before = c.lines
            if (last != null && near && (fresh.isEmpty() || fresh == last.lines)) {
                out[out.lastIndex] = Cue(last.from, maxOf(last.to, c.to), last.lines)
                continue
            }
            if (fresh.isEmpty()) continue
            // Never two at once where one only goes on into the next.
            if (last != null && last.to > c.from && near) out[out.lastIndex] = Cue(last.from, maxOf(last.from + 1, c.from), last.lines)
            out += Cue(c.from, c.to, fresh)
        }
        return out
    }

    private fun ms(s: String): Long {
        val p = s.replace(',', '.').split(':')
        val sec = p.last().split('.')
        var v = 0L
        for (x in p.dropLast(1)) v = v * 60 + (x.toLongOrNull() ?: 0)
        return (v * 60 + (sec[0].toLongOrNull() ?: 0)) * 1000 + (sec.getOrNull(1)?.padEnd(3, '0')?.toLongOrNull() ?: 0)
    }

    private fun clock(ms: Long): String = String.format(java.util.Locale.ROOT, "%02d:%02d:%02d,%03d", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/** A video's subtitles fetched: a file, or a stream's list of small ones. */
object SubtitleText {
    private const val PIECES = 4_000

    suspend fun of(http: OkHttpClient, asking: Asking, url: String): String {
        val text = Streams.text(http, asking, url, Subtitles.MAX)
        val list = (Hls.read(text, url) ?: return text) as? HlsList.Media ?: throw IOException("no subtitles in the list")
        val out = StringBuilder()
        for (p in list.list.pieces.take(PIECES)) {
            out.append(Streams.text(http, asking, p.url, Subtitles.MAX)).append("\n\n")
            if (out.length > Subtitles.MAX) throw IOException("more subtitles than a video has")
        }
        return out.toString()
    }
}
