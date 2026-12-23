package ke.co.kavangi.dannex.video

import org.w3c.dom.Element
import org.w3c.dom.Node
import org.xml.sax.InputSource
import java.io.StringReader
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.math.ceil

/** One stream of an MPEG-DASH list: a quality, or a sound. */
data class DashStream(
    val id: String,
    val mime: String,
    val codecs: String?,
    val width: Int,
    val height: Int,
    val fps: Double,
    /** Bits a second. */
    val rate: Long,
    val language: String?,
    /** Its pieces; empty when it is one file ([file]). */
    val list: PieceList,
    /** The whole stream in one file, asked for as any download. */
    val file: String? = null,
)

sealed interface DashList {
    data class Streams(val ms: Long, val live: Boolean, val pictures: List<DashStream>, val sounds: List<DashStream>, val subtitles: List<DashStream>) : DashList

    /** Encrypted with a protection system (DRM): never attempted. */
    data object Protected : DashList
}

/**
 * MPEG-DASH lists (ISO/IEC 23009-1) read for a video that is over: templates by number or time,
 * timelines, lists of addresses, and single files. Periods follow each other as breaks.
 */
object Dash {
    private const val MAX_PIECES = 100_000

    fun isManifest(text: String) = text.length < 16_000_000 && text.take(4_000).contains("<MPD")

    fun read(text: String, url: String): DashList? {
        // No list needs a document type, and what one could name (files, other addresses) is never read.
        if (!isManifest(text) || text.contains("<!DOCTYPE", true) || text.contains("<!ENTITY", true)) return null
        val root = runCatching {
            DocumentBuilderFactory.newInstance().apply { isNamespaceAware = false }.newDocumentBuilder().parse(InputSource(StringReader(text.trimStart('\uFEFF')))).documentElement
        }.getOrNull() ?: return null
        if (root.tag != "MPD") return null
        val live = root.getAttribute("type") == "dynamic"
        val whole = seconds(root.getAttribute("mediaPresentationDuration"))
        val base = base(url, root)
        val periods = root.kids("Period")
        val found = LinkedHashMap<String, DashStream>()
        var protectedMedia = false
        for ((i, p) in periods.withIndex()) {
            val length = seconds(p.getAttribute("duration")).takeIf { it > 0 }
                ?: periods.getOrNull(i + 1)?.let { seconds(it.getAttribute("start")) - seconds(p.getAttribute("start")) }?.takeIf { it > 0 }
                ?: (whole - seconds(p.getAttribute("start"))).takeIf { it > 0 } ?: whole
            val periodBase = base(base, p)
            for (set in p.kids("AdaptationSet")) {
                if (set.kids("ContentProtection").isNotEmpty()) {
                    protectedMedia = true
                    continue
                }
                val setBase = base(periodBase, set)
                for (r in set.kids("Representation")) {
                    if (r.kids("ContentProtection").isNotEmpty()) {
                        protectedMedia = true
                        continue
                    }
                    val s = stream(p, set, r, base(setBase, r), length, i) ?: continue
                    val kind = s.mime.substringBefore('/')
                    // The same quality of the next period goes on where this one ends.
                    val key = "$kind ${s.width}x${s.height} ${s.codecs?.substringBefore('.')} ${s.language.orEmpty()} ${if (kind == "video") "" else s.rate / 24_000}"
                    val before = found[key]
                    found[key] = when {
                        before == null -> s
                        // The same quality twice in one period: the better of them.
                        i == 0 -> if (before.rate >= s.rate) before else s
                        before.list.pieces.isEmpty() || s.list.pieces.isEmpty() || before.list.pieces.last().group == i -> before
                        else -> follow(before, s, i)
                    }
                }
            }
        }
        val all = found.values.toList()
        val pictures = all.filter { it.mime.startsWith("video") }.sortedWith(compareBy({ it.height }, { it.rate }))
        val sounds = all.filter { it.mime.startsWith("audio") }.sortedBy { it.rate }
        if (pictures.isEmpty() && sounds.isEmpty()) return if (protectedMedia) DashList.Protected else null
        val total = if (whole > 0) whole else periods.sumOf { seconds(it.getAttribute("duration")) }
        return DashList.Streams((total * 1000).toLong(), live, pictures, sounds, all.filter { it.mime.startsWith("text") || it.mime.contains("ttml") })
    }

    private fun follow(a: DashStream, b: DashStream, group: Int): DashStream {
        val starts = a.list.starts + b.list.starts
        val moved = b.list.pieces.map { it.copy(start = if (it.start >= 0) it.start + a.list.starts.size else -1, group = group, n = it.n + a.list.pieces.size) }
        return a.copy(list = a.list.copy(pieces = (a.list.pieces + moved).take(MAX_PIECES), starts = starts))
    }

    private fun stream(period: Element, set: Element, r: Element, base: String, seconds: Double, group: Int): DashStream? {
        fun attr(name: String) = r.getAttribute(name).ifEmpty { set.getAttribute(name) }
        val mime = attr("mimeType").ifEmpty { set.getAttribute("contentType").let { if (it.isEmpty()) "" else "$it/mp4" } }.ifEmpty { return null }
        val fps = attr("frameRate").let { f -> if ('/' in f) (f.substringBefore('/').toDoubleOrNull() ?: 0.0) / (f.substringAfter('/').toDoubleOrNull() ?: 1.0) else f.toDoubleOrNull() ?: 0.0 }
        val id = r.getAttribute("id")
        val rate = r.getAttribute("bandwidth").toLongOrNull() ?: 0
        val levels = listOf(r, set, period)
        val made = DashStream(
            id, mime, attr("codecs").ifEmpty { null }, attr("width").toIntOrNull() ?: 0, attr("height").toIntOrNull() ?: 0, fps, rate,
            set.getAttribute("lang").ifEmpty { null }, PieceList(emptyList()),
        )
        val templates = levels.flatMap { it.kids("SegmentTemplate") }
        if (templates.isNotEmpty()) return made.copy(list = template(templates, base, id, rate, seconds, group) ?: return null)
        val lists = levels.flatMap { it.kids("SegmentList") }
        if (lists.isNotEmpty()) return made.copy(list = listed(lists, base, group))
        // One file (SegmentBase, or nothing said).
        return made.copy(file = base)
    }

    private fun template(levels: List<Element>, base: String, id: String, rate: Long, seconds: Double, group: Int): PieceList? {
        fun attr(name: String) = levels.firstNotNullOfOrNull { e -> e.getAttribute(name).ifEmpty { null } }
        val media = attr("media") ?: return null
        val scale = attr("timescale")?.toLongOrNull()?.takeIf { it > 0 } ?: 1
        val first = attr("startNumber")?.toLongOrNull() ?: 1
        val start = attr("initialization")?.let { listOf(Piece(Address.join(base, fill(it, id, rate, 0, 0)))) }.orEmpty()
        val at = if (start.isEmpty()) -1 else 0
        val pieces = mutableListOf<Piece>()
        val timeline = levels.firstNotNullOfOrNull { it.kids("SegmentTimeline").firstOrNull() }
        if (timeline != null) {
            var t = 0L
            var n = first
            val offset = attr("presentationTimeOffset")?.toLongOrNull() ?: 0
            for (s in timeline.kids("S")) {
                s.getAttribute("t").toLongOrNull()?.let { t = it }
                val d = s.getAttribute("d").toLongOrNull()?.takeIf { it > 0 } ?: return null
                var repeat = s.getAttribute("r").toLongOrNull() ?: 0
                // "Until the end": as many as the period holds.
                if (repeat < 0) repeat = ceil((seconds * scale - (t - offset)) / d).toLong().coerceAtLeast(1) - 1
                for (k in 0..repeat) {
                    if (pieces.size >= MAX_PIECES) break
                    pieces += Piece(Address.join(base, fill(media, id, rate, n, t)), ms = d * 1000 / scale, start = at, group = group, n = n)
                    t += d
                    n++
                }
            }
        } else {
            val d = attr("duration")?.toDoubleOrNull()?.takeIf { it > 0 } ?: return null
            if (seconds <= 0) return null
            val count = ceil(seconds * scale / d - 0.001).toLong().coerceIn(1, MAX_PIECES.toLong())
            for (k in 0 until count) {
                val n = first + k
                pieces += Piece(Address.join(base, fill(media, id, rate, n, (k * d).toLong())), ms = (d * 1000 / scale).toLong(), start = at, group = group, n = n)
            }
        }
        return PieceList(pieces, start)
    }

    private fun listed(levels: List<Element>, base: String, group: Int): PieceList {
        val scale = levels.firstNotNullOfOrNull { it.getAttribute("timescale").toLongOrNull() } ?: 1
        val d = levels.firstNotNullOfOrNull { it.getAttribute("duration").toLongOrNull() } ?: 0
        fun range(s: String): Pair<Long, Long> = if (s.isEmpty()) -1L to -1L else (s.substringBefore('-').toLongOrNull() ?: -1L) to (s.substringAfter('-').toLongOrNull() ?: -1L)
        val start = levels.firstNotNullOfOrNull { it.kids("Initialization").firstOrNull() }?.let { i ->
            val r = range(i.getAttribute("range"))
            Piece(Address.join(base, i.getAttribute("sourceURL")), r.first, r.second)
        }
        val pieces = levels.first { it.kids("SegmentURL").isNotEmpty() || it === levels.last() }.kids("SegmentURL").take(MAX_PIECES).mapIndexed { i, s ->
            val r = range(s.getAttribute("mediaRange"))
            Piece(Address.join(base, s.getAttribute("media")), r.first, r.second, ms = d * 1000 / scale.coerceAtLeast(1), start = if (start == null) -1 else 0, group = group, n = i.toLong())
        }
        return PieceList(pieces, listOfNotNull(start))
    }

    /** `$RepresentationID$`, `$Number%05d$`, `$Time$`, `$Bandwidth$` filled in. */
    internal fun fill(t: String, id: String, rate: Long, number: Long, time: Long): String =
        Regex("\\$(RepresentationID|Number|Time|Bandwidth|)(?:%0(\\d{1,2})d)?\\$").replace(t) { m ->
            val width = m.groupValues[2].toIntOrNull() ?: 0
            when (m.groupValues[1]) {
                "RepresentationID" -> id
                "Number" -> number.toString().padStart(width, '0')
                "Time" -> time.toString().padStart(width, '0')
                "Bandwidth" -> rate.toString().padStart(width, '0')
                else -> "$"
            }
        }

    /** `PT1H2M3.5S` in seconds; 0 when it isn't one. */
    internal fun seconds(s: String): Double {
        val m = Regex("^P(?:(\\d+)D)?(?:T(?:(\\d+)H)?(?:(\\d+)M)?(?:([\\d.]+)S)?)?$").find(s.trim()) ?: return 0.0
        val (d, h, min, sec) = m.destructured
        return (d.toDoubleOrNull() ?: 0.0) * 86_400 + (h.toDoubleOrNull() ?: 0.0) * 3600 + (min.toDoubleOrNull() ?: 0.0) * 60 + (sec.toDoubleOrNull() ?: 0.0)
    }

    private fun base(above: String, e: Element): String = e.kids("BaseURL").firstOrNull()?.textContent?.trim()?.takeIf { it.isNotEmpty() }?.let { Address.join(above, it) } ?: above

    private val Element.tag get() = tagName.substringAfter(':')

    private fun Element.kids(name: String): List<Element> {
        val out = mutableListOf<Element>()
        var c: Node? = firstChild
        while (c != null) {
            if (c is Element && c.tag == name) out += c
            c = c.nextSibling
        }
        return out
    }
}
