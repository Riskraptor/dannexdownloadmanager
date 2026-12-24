package ke.co.kavangi.dannex.video

import java.io.OutputStream

/** What a stream's bytes are, by how they begin. */
enum class Kind { TS, MP4, WEBM, ADTS, MP3, OGG, AC3, UNKNOWN }

/**
 * A piece's content looked at before it is kept, as the desktop does
 * (`crates/tools/src/pieces/content.rs`): some sites put a small picture's header before the
 * media; it is cut off.
 */
object Content {
    /** How far into a piece its media may begin. */
    private const val LOOK = 8 * 1024

    fun kindOf(b: ByteArray, at: Int = 0, length: Int = b.size): Kind {
        fun u(i: Int) = if (at + i < length) b[at + i].toInt() and 0xff else -1
        fun tag(i: Int, s: String) = s.indices.all { u(i + it) == s[it].code }
        return when {
            u(0) == 0x47 && (at + 188 >= length || u(188) == 0x47) && (at + 376 >= length || u(376) == 0x47) -> Kind.TS
            BOXES.any { tag(4, it) } -> Kind.MP4
            u(0) == 0x1a && u(1) == 0x45 && u(2) == 0xdf && u(3) == 0xa3 -> Kind.WEBM
            tag(0, "OggS") -> Kind.OGG
            tag(0, "ID3") -> afterId3(b, at, length)
            u(0) == 0x0b && u(1) == 0x77 -> Kind.AC3
            u(0) == 0xff && (u(1) and 0xf6) == 0xf0 -> Kind.ADTS
            u(0) == 0xff && (u(1) and 0xe0) == 0xe0 && (u(1) and 0x06) != 0 -> Kind.MP3
            else -> Kind.UNKNOWN
        }
    }

    private val BOXES = listOf("ftyp", "styp", "moof", "moov", "sidx", "emsg", "prft", "free", "mdat")

    private fun afterId3(b: ByteArray, at: Int, length: Int): Kind {
        val end = at + id3Size(b, at)
        return if (end + 2 <= length) kindOf(b, end, length).takeIf { it != Kind.UNKNOWN } ?: Kind.MP3 else Kind.ADTS
    }

    /** The whole size of the ID3 tag at [at] in [b]. */
    fun id3Size(b: ByteArray, at: Int): Int {
        if (b.size < at + 10) return 0
        val n = (b[at + 6].toInt() and 0x7f shl 21) or (b[at + 7].toInt() and 0x7f shl 14) or (b[at + 8].toInt() and 0x7f shl 7) or (b[at + 9].toInt() and 0x7f)
        return 10 + n + if (b[at + 5].toInt() and 0x10 != 0) 10 else 0
    }

    /** The clock (90 kHz) a packed sound's first ID3 tag carries for its stream, or -1. */
    fun clockOf(b: ByteArray): Long {
        if (b.size < 10 || b[0] != 'I'.code.toByte() || b[1] != 'D'.code.toByte() || b[2] != '3'.code.toByte()) return -1
        val owner = "com.apple.streaming.transportStreamTimestamp\u0000".toByteArray(Charsets.ISO_8859_1)
        val end = minOf(id3Size(b, 0), b.size)
        outer@ for (i in 10 until end - owner.size - 7) {
            for (j in owner.indices) if (b[i + j] != owner[j]) continue@outer
            var v = 0L
            for (j in 0 until 8) v = (v shl 8) or (b[i + owner.size + j].toLong() and 0xff)
            return v and 0x1ffffffffL
        }
        return -1
    }

    /** Where a piece's media begins in its first bytes [b] ([length] of them); 0 when it starts with it, or none is found. */
    fun begins(b: ByteArray, length: Int): Int {
        if (kindOf(b, 0, length) != Kind.UNKNOWN) return 0
        // Only a picture's header hides media: nothing else is searched through.
        fun u(i: Int) = if (i < length) b[i].toInt() and 0xff else -1
        val picture = (u(0) == 0x89 && u(1) == 0x50 && u(2) == 0x4e) || (u(0) == 0xff && u(1) == 0xd8) || (u(0) == 0x47 && u(1) == 0x49 && u(2) == 0x46) ||
            (u(0) == 0x42 && u(1) == 0x4d) || (u(0) == 0x52 && u(1) == 0x49 && u(2) == 0x46 && u(3) == 0x46)
        if (!picture) return 0
        for (i in 1 until length - 8) {
            val ts = u(i) == 0x47 && i + 376 < length && u(i + 188) == 0x47 && u(i + 376) == 0x47
            if (ts) return i
            if (listOf("ftyp", "styp", "moof").any { t -> t.indices.all { u(i + 4 + it) == t[it].code } } && u(i) == 0) return i
        }
        return 0
    }

    /** Writes a piece to [to] without what some sites put before its media. */
    class Cleaner(private val to: OutputStream, on: Boolean = true) {
        private var head: ByteArray? = if (on) ByteArray(0) else null

        fun write(b: ByteArray, at: Int, n: Int) {
            val h = head
            if (h == null) {
                to.write(b, at, n)
                return
            }
            val all = h + b.copyOfRange(at, at + n)
            if (all.size < LOOK) head = all else flush(all)
        }

        private fun flush(all: ByteArray) {
            head = null
            val from = begins(all, minOf(all.size, LOOK))
            to.write(all, from, all.size - from)
        }

        fun end() {
            head?.let { if (it.isNotEmpty()) flush(it) }
        }
    }
}
