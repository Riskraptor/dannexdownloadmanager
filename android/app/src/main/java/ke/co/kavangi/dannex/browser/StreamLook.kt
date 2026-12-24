package ke.co.kavangi.dannex.browser

import kotlin.math.roundToInt

/** What a stream's list says: how long it is, in which qualities, and whether it is protected. */
data class StreamLook(
    val seconds: Int? = null,
    /** What its qualities are called (the 1080 of 1080p: a picture's shorter side), best first. */
    val lines: List<Int> = emptyList(),
    /** The lists of its qualities, sound and subtitles: parts of this stream, not streams of their own. */
    val parts: List<String> = emptyList(),
    /** Protected by the site (DRM); a plain AES-128 key, which any player fetches, isn't that. */
    val locked: Boolean = false,
    val live: Boolean = false,
) {
    companion object {
        private val ATTRIBUTE = Regex("([A-Z0-9-]+)=(\"[^\"]*\"|[^,]*)")
        private val PICTURE = Regex("<(?:Representation|AdaptationSet)\\s[^>]*>")
        private val HEIGHT = Regex("\\sheight=\"(\\d{2,5})\"")
        private val WIDTH = Regex("\\swidth=\"(\\d{2,5})\"")
        private val DYNAMIC = Regex("<MPD[^>]*\\stype=\"dynamic\"")
        private val LENGTH = Regex("mediaPresentationDuration=\"([^\"]+)\"")
        private val ISO = Regex("^P(?:(\\d+)D)?(?:T(?:(\\d+)H)?(?:(\\d+)M)?(?:([\\d.]+)S)?)?$")
        private const val MOST_LINES = 50_000

        /** Reads an HLS or DASH list ([text], asked at [url]); null when it is neither. */
        fun read(text: String, url: String): StreamLook? = when {
            text.trimStart('\uFEFF', ' ', '\r', '\n').startsWith("#EXTM3U") -> hls(text, url)
            text.contains("<MPD") -> dash(text)
            else -> null
        }

        private fun attributes(line: String): Map<String, String> =
            ATTRIBUTE.findAll(line.substringAfter(':', "")).associate { it.groupValues[1] to it.groupValues[2].trim('"') }

        private fun hls(text: String, url: String): StreamLook {
            var seconds = 0.0
            var ended = false
            var locked = false
            val lines = sortedSetOf<Int>(reverseOrder())
            val parts = LinkedHashSet<String>()
            var variantNext = false
            for (raw in text.lineSequence().take(MOST_LINES)) {
                val line = raw.trim()
                when {
                    line.startsWith("#EXT-X-STREAM-INF") -> {
                        attributes(line)["RESOLUTION"]?.let { size ->
                            called(size.substringBefore('x').toIntOrNull(), size.substringAfter('x').toIntOrNull())
                        }?.let { lines += it }
                        variantNext = true
                    }
                    line.startsWith("#EXT-X-MEDIA:") || line.startsWith("#EXT-X-I-FRAME-STREAM-INF") ->
                        attributes(line)["URI"]?.let { parts += resolve(url, it) }
                    line.startsWith("#EXT-X-KEY") || line.startsWith("#EXT-X-SESSION-KEY") -> {
                        val a = attributes(line)
                        val method = a["METHOD"].orEmpty()
                        val format = a["KEYFORMAT"] ?: "identity"
                        if (method != "NONE" && (method.startsWith("SAMPLE-AES") || format != "identity")) locked = true
                    }
                    line.startsWith("#EXTINF:") ->
                        seconds += line.substring(8).substringBefore(',').trim().toDoubleOrNull()?.takeIf { it in 0.0..86_400.0 } ?: 0.0
                    line.startsWith("#EXT-X-ENDLIST") -> ended = true
                    line.startsWith("#") || line.isEmpty() -> Unit
                    variantNext -> {
                        parts += resolve(url, line)
                        variantNext = false
                    }
                }
            }
            return StreamLook(
                seconds = if (ended && seconds >= 1) seconds.roundToInt() else null,
                lines = lines.toList(), parts = parts.toList(), locked = locked, live = seconds > 0 && !ended,
            )
        }

        private fun dash(text: String): StreamLook {
            val live = DYNAMIC.containsMatchIn(text)
            return StreamLook(
                seconds = if (live) null else LENGTH.find(text)?.groupValues?.get(1)?.let(::isoSeconds),
                lines = PICTURE.findAll(text).mapNotNull { called(number(WIDTH, it.value), number(HEIGHT, it.value)) }
                    .distinct().sortedDescending().toList(),
                locked = text.contains("<ContentProtection"),
                live = live,
            )
        }

        private fun number(of: Regex, tag: String): Int? = of.find(tag)?.groupValues?.get(1)?.toIntOrNull()

        /** What a picture of this size is called: a phone's upright 1080 × 1920 is 1080p too. */
        private fun called(width: Int?, height: Int?): Int? = height?.let { h -> width?.takeIf { it > 0 }?.let { minOf(it, h) } ?: h }

        /** `PT1H2M3.5S` in seconds. */
        fun isoSeconds(v: String): Int? {
            val (d, h, m, s) = ISO.find(v.trim())?.destructured ?: return null
            val total = (d.toLongOrNull() ?: 0) * 86_400 + (h.toLongOrNull() ?: 0) * 3_600 + (m.toLongOrNull() ?: 0) * 60 + (s.toDoubleOrNull() ?: 0.0).toLong()
            return total.takeIf { it in 1..Int.MAX_VALUE.toLong() }?.toInt()
        }

        /** [ref] as seen from [base] (a list's lines are addresses relative to the list's own). */
        fun resolve(base: String, ref: String): String =
            runCatching { java.net.URI(base).resolve(ref.replace(" ", "%20")).toString() }.getOrDefault(ref)
    }
}
