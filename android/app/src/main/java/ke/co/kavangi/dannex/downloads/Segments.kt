package ke.co.kavangi.dannex.downloads

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

/**
 * One part of a file, fetched over a connection of its own: bytes [start]..[end] (inclusive;
 * [end] -1 while the size is unknown), [done] of them saved.
 */
@Serializable
data class Segment(val start: Long, val end: Long, val done: Long = 0) {
    /** The next byte to fetch. */
    val next: Long get() = start + done

    /** Bytes left; -1 while the size is unknown. */
    val left: Long get() = if (end < 0) -1 else (end - next + 1).coerceAtLeast(0)

    val complete: Boolean get() = end >= 0 && next > end
}

/** What a `Content-Range: bytes 0-99/1234` answer says: where its bytes start, and the file's size (-1: not said). */
data class ContentRange(val from: Long, val total: Long) {
    companion object {
        fun of(header: String?): ContentRange? {
            val h = header?.trim()?.removePrefix("bytes")?.trim() ?: return null
            val from = h.substringBefore('/').substringBefore('-').trim().toLongOrNull() ?: return null
            return ContentRange(from, h.substringAfter('/', "").trim().toLongOrNull() ?: -1)
        }
    }
}

/**
 * How a download is cut into parts, and how an idle connection takes half of the largest part
 * still running (so the last bytes don't trail behind one slow connection). Pure, tested
 * without Android.
 */
object Segments {
    /** No part is cut smaller than this: a connection costs a round trip. */
    const val MIN_PART = 512L * 1024

    private val json = Json { ignoreUnknownKeys = true }
    private val list = ListSerializer(Segment.serializer())

    /**
     * Parts for a file of [size] bytes over [connections] connections: as many as the size
     * allows (each at least [MIN_PART]), one when the server doesn't take ranges or the size
     * is unknown.
     */
    fun plan(size: Long, connections: Int, ranges: Boolean): List<Segment> {
        if (size <= 0) return listOf(Segment(0, if (size == 0L) -1 else -1))
        val n = if (!ranges) 1 else connections.coerceAtLeast(1).toLong().coerceAtMost((size / MIN_PART).coerceAtLeast(1)).toInt()
        val chunk = size / n
        return (0 until n).map { i ->
            val start = i * chunk
            val end = if (i == n - 1) size - 1 else start + chunk - 1
            Segment(start, end)
        }
    }

    /**
     * Cut the part with the most bytes left in two, when it has at least twice [MIN_PART] left:
     * it keeps the first half, the new part (returned with the list) takes the second.
     */
    fun split(parts: List<Segment>): Pair<List<Segment>, Int>? {
        val i = parts.indices.filter { parts[it].end >= 0 && !parts[it].complete }
            .maxByOrNull { parts[it].left } ?: return null
        val p = parts[i]
        if (p.left < 2 * MIN_PART) return null
        val mid = p.next + p.left / 2
        val out = parts.toMutableList()
        out[i] = p.copy(end = mid - 1)
        out += Segment(mid, p.end)
        return out to out.lastIndex
    }

    fun done(parts: List<Segment>): Long = parts.sumOf { it.done }

    fun complete(parts: List<Segment>): Boolean = parts.isNotEmpty() && parts.all { it.complete }

    fun encode(parts: List<Segment>): String = json.encodeToString(list, parts)

    fun decode(s: String?): List<Segment> =
        if (s.isNullOrBlank()) emptyList() else runCatching { json.decodeFromString(list, s) }.getOrDefault(emptyList())
}
