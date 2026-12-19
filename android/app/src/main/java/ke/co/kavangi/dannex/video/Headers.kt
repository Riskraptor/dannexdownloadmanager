package ke.co.kavangi.dannex.video

import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi

/**
 * What a file says of its picture before the first frame, read out of that frame for the streams
 * that say it nowhere else: VP9 from a WebM without it, H.264 and H.265 with their parameters in band.
 */
@OptIn(UnstableApi::class)
internal object Headers {
    private val START = byteArrayOf(0, 0, 0, 1)

    fun missing(f: Format): Boolean = when (familyOf(f)) {
        Codec.Family.H264 -> f.initializationData.size < 2
        Codec.Family.H265, Codec.Family.VP9 -> f.initializationData.isEmpty()
        else -> false
    }

    /** [f] with what its first whole [frame] says; as it is when that says nothing either. */
    fun from(f: Format, frame: ByteArray): Format {
        val said = when (familyOf(f)) {
            Codec.Family.H264 -> units(frame) { it and 0x1f }.let { u -> listOfNotNull(u[7], u[8]).takeIf { it.size == 2 } }
            Codec.Family.H265 -> units(frame) { it shr 1 and 0x3f }.let { u -> listOfNotNull(u[32], u[33], u[34]).takeIf { it.size == 3 } }?.let { listOf(it.reduce { a, b -> a + b }) }
            Codec.Family.VP9 -> vp9(frame, f.width.toLong() * f.height)?.let { listOf(it) }
            else -> null
        } ?: return f
        return f.buildUpon().setInitializationData(said).build()
    }

    /** The first unit of each type in [b], with a start code before it. */
    private fun units(b: ByteArray, type: (Int) -> Int): Map<Int, ByteArray> {
        val starts = (0 until b.size - 3).filter { b[it].toInt() == 0 && b[it + 1].toInt() == 0 && b[it + 2].toInt() == 1 }
        val out = HashMap<Int, ByteArray>()
        for ((n, s) in starts.withIndex()) {
            var end = starts.getOrElse(n + 1) { b.size }
            // The zero of a longer start code belongs to it, not to the unit before.
            while (end > s + 3 && b[end - 1].toInt() == 0) end--
            if (end > s + 3) out.getOrPut(type(b[s + 3].toInt() and 0xff)) { START + b.copyOfRange(s + 3, end) }
        }
        return out
    }

    /** A VP9 key frame's beginning (bitstream specification, 6.2) as WebM's codec description: profile, level, depth, colour samples. */
    private fun vp9(b: ByteArray, pixels: Long): ByteArray? {
        var at = 0
        fun bits(n: Int): Int {
            var v = 0
            repeat(n) {
                v = v shl 1 or ((b.getOrElse(at shr 3) { 0 }.toInt() shr (7 - (at and 7))) and 1)
                at++
            }
            return v
        }
        if (bits(2) != 2) return null
        val profile = bits(1) or (bits(1) shl 1)
        if (profile == 3) bits(1)
        // A frame that only shows an older one, or is drawn from others, says nothing of them.
        if (bits(1) != 0 || bits(1) != 0) return null
        bits(2)
        if (bits(24) != 0x498342) return null
        val depth = if (profile < 2) 8 else if (bits(1) == 1) 12 else 10
        val rgb = bits(3) == 7
        val chroma = when {
            rgb -> 3
            profile and 1 == 0 -> 1
            else -> {
                bits(1)
                when (bits(2)) {
                    3 -> 1
                    2 -> 2
                    else -> 3
                }
            }
        }
        val level = when {
            pixels <= 36_864 -> 10
            pixels <= 73_728 -> 11
            pixels <= 122_880 -> 20
            pixels <= 245_760 -> 21
            pixels <= 552_960 -> 30
            pixels <= 983_040 -> 31
            pixels <= 2_228_224 -> 41
            pixels <= 8_912_896 -> 51
            else -> 61
        }
        return byteArrayOf(1, 1, profile.toByte(), 2, 1, level.toByte(), 3, 1, depth.toByte(), 4, 1, chroma.toByte())
    }
}
