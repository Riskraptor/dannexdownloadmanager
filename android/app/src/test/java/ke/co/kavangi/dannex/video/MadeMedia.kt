package ke.co.kavangi.dannex.video

import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.muxer.BufferInfo
import androidx.media3.muxer.FragmentedMp4Muxer
import androidx.media3.muxer.Mp4Muxer
import androidx.media3.muxer.Muxer
import androidx.media3.muxer.SeekableMuxerOutput
import androidx.media3.muxer.WebmMuxer
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.random.Random

/**
 * Small media made here for the tests, nobody's film: H.264 and VP9 pictures whose frames hold
 * noise (nothing decodes them), AAC and Opus sounds the same way, as files, as broadcasts'
 * packets (MPEG-TS) and as streams' fragments.
 */
object MadeMedia {
    const val FRAME_US = 40_000L
    const val RATE = 44_100
    private const val AAC_FRAME = 1_024

    private class Bits {
        private val out = ByteArrayOutputStream()
        private var now = 0
        private var n = 0
        fun u(v: Int, bits: Int) = apply {
            for (i in bits - 1 downTo 0) {
                now = (now shl 1) or ((v shr i) and 1)
                if (++n == 8) {
                    out.write(now)
                    now = 0
                    n = 0
                }
            }
        }

        fun ue(v: Int) = apply {
            val x = v + 1
            val len = 32 - Integer.numberOfLeadingZeros(x)
            u(0, len - 1)
            u(x, len)
        }

        /** The stop bit, and zeros to the byte's end. */
        fun end(): ByteArray {
            u(1, 1)
            while (n != 0) u(0, 1)
            return out.toByteArray()
        }
    }

    private val START = byteArrayOf(0, 0, 0, 1)

    fun sps(width: Int = 320, height: Int = 240): ByteArray = byteArrayOf(0x67, 66, 0xc0.toByte(), 30) +
        Bits().ue(0).ue(0).ue(2).ue(1).u(0, 1).ue(width / 16 - 1).ue(height / 16 - 1).u(1, 1).u(1, 1).u(0, 1).u(0, 1).end()

    val pps: ByteArray = byteArrayOf(0x68) + Bits().ue(0).ue(0).u(0, 1).u(0, 1).ue(0).ue(0).ue(0).u(0, 1).u(0, 2).ue(0).ue(0).ue(0).u(0, 1).u(0, 1).u(0, 1).end()

    /** Bytes without a zero: nothing in them looks like the beginning of a unit. */
    private fun noise(n: Int, seed: Int) = Random(seed).let { r -> ByteArray(n) { (r.nextInt(1, 200)).toByte() } }

    private fun slice(i: Int, key: Boolean, gop: Int): ByteArray {
        val head = Bits().ue(0).ue(if (key) 7 else 5).ue(0).u(i % gop and 0xf, 4)
        if (key) head.ue(i / gop % 4)
        return byteArrayOf(if (key) 0x65 else 0x41) + head.end() + noise(if (key) 1_500 else 300, i)
    }

    class Frame(val timeUs: Long, val key: Boolean, val data: ByteArray)

    /** [n] pictures, a whole one every [gop]; [delimited]: each begins with a unit that says so, as most broadcasts have it. */
    fun pictures(n: Int, gop: Int = 25, delimited: Boolean = false, inBand: Boolean = false, width: Int = 320): List<Frame> = List(n) { i ->
        val key = i % gop == 0
        var d = ByteArray(0)
        if (delimited) d += START + byteArrayOf(9, 0xf0.toByte())
        if (inBand && key) d += START + sps(width) + START + pps
        Frame(i * FRAME_US, key, d + START + slice(i, key, gop))
    }

    /** [n] moments of sound, each 1024 samples. */
    fun sounds(n: Int): List<Frame> = List(n) { i -> Frame(i * AAC_FRAME * 1_000_000L / RATE, true, noise(180, 5_000 + i)) }

    /** How many moments of sound play [seconds]. */
    fun soundsFor(seconds: Int) = seconds * RATE / AAC_FRAME

    fun h264(width: Int = 320, height: Int = 240): Format = Format.Builder().setSampleMimeType(MimeTypes.VIDEO_H264).setWidth(width).setHeight(height)
        .setInitializationData(listOf(START + sps(width, height), START + pps)).build()

    // AAC-LC, 44100 Hz, stereo.
    val aac: Format = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_AAC).setSampleRate(RATE).setChannelCount(2).setInitializationData(listOf(byteArrayOf(0x12, 0x10))).build()

    val opus: Format = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_OPUS).setLanguage("en").setSampleRate(48_000).setChannelCount(2).setInitializationData(
        listOf(
            ByteBuffer.allocate(19).order(ByteOrder.LITTLE_ENDIAN).put("OpusHead".toByteArray()).put(1).put(2).putShort(312).putInt(48_000).putShort(0).put(0).array(),
            ByteBuffer.allocate(8).order(ByteOrder.nativeOrder()).putLong(6_500_000).array(),
            ByteBuffer.allocate(8).order(ByteOrder.nativeOrder()).putLong(80_000_000).array(),
        ),
    ).build()

    val vp9: Format = Format.Builder().setSampleMimeType(MimeTypes.VIDEO_VP9).setWidth(320).setHeight(240).setInitializationData(listOf(byteArrayOf(1, 1, 0, 2, 1, 10, 3, 1, 8, 4, 1, 0))).build()

    private fun fill(m: Muxer, tracks: List<Pair<Format, List<Frame>>>) {
        val ids = tracks.map { m.addTrack(it.first) }
        // In order of time, and each track's frames in the order given: as they are stored, not as they are shown.
        val all = tracks.flatMapIndexed { i, t ->
            var most = Long.MIN_VALUE
            t.second.map {
                most = maxOf(most, it.timeUs)
                Triple(most, ids[i], it)
            }
        }.sortedBy { it.first }.map { it.second to it.third }
        for ((id, f) in all) m.writeSampleData(id, ByteBuffer.wrap(f.data.copyOf()), BufferInfo(f.timeUs, f.data.size, if (f.key) C.BUFFER_FLAG_KEY_FRAME else 0))
        m.close()
    }

    fun mp4(to: File, vararg tracks: Pair<Format, List<Frame>>): File {
        fill(Mp4Muxer.Builder(FileOutputStream(to)).build(), tracks.toList())
        return to
    }

    fun webm(to: File, vararg tracks: Pair<Format, List<Frame>>): File {
        fill(WebmMuxer.Builder(SeekableMuxerOutput.of(FileOutputStream(to))).build(), tracks.toList())
        return to
    }

    /** A stream in fragments: its header, then pieces of about [ms] each. */
    fun fragments(track: Pair<Format, List<Frame>>, ms: Long): Pair<ByteArray, List<ByteArray>> {
        val out = ByteArrayOutputStream()
        fill(FragmentedMp4Muxer.Builder(out).setFragmentDurationMs(ms).build(), listOf(track))
        val all = out.toByteArray()
        val cuts = mutableListOf<Int>()
        var at = 0
        while (at + 8 <= all.size) {
            val size = ByteBuffer.wrap(all, at, 4).int
            if (String(all, at + 4, 4) == "moof") cuts += at
            at += if (size <= 0) break else size
        }
        val pieces = cuts.mapIndexed { i, c -> all.copyOfRange(c, cuts.getOrElse(i + 1) { at.coerceAtMost(all.size) }) }
        return all.copyOfRange(0, cuts.first()) to pieces
    }

    /** One moment of AAC as broadcasts carry it, with its own small header. */
    fun adts(data: ByteArray): ByteArray {
        val size = data.size + 7
        return byteArrayOf(
            0xff.toByte(), 0xf1.toByte(), (1 shl 6 or (4 shl 2)).toByte(), (2 shl 6 or (size shr 11)).toByte(), (size shr 3).toByte(), ((size and 7) shl 5 or 0x1f).toByte(), 0xfc.toByte(),
        ) + data
    }

    // ---- packets -----------------------------------------------------------------------------

    private const val VIDEO = 0x101
    private const val AUDIO = 0x102

    private class Ts {
        private val out = ByteArrayOutputStream()
        private val counters = HashMap<Int, Int>()

        fun put(pid: Int, payload: ByteArray) {
            var at = 0
            while (at < payload.size) {
                val left = payload.size - at
                val room = 184
                val take = minOf(left, room)
                val stuffing = room - take
                val c = counters.getOrDefault(pid, 0)
                counters[pid] = (c + 1) and 0xf
                val p = ByteArrayOutputStream(188)
                p.write(0x47)
                p.write((if (at == 0) 0x40 else 0) or (pid shr 8))
                p.write(pid and 0xff)
                p.write((if (stuffing > 0) 0x30 else 0x10) or c)
                if (stuffing > 0) {
                    p.write(stuffing - 1)
                    if (stuffing > 1) {
                        p.write(0)
                        repeat(stuffing - 2) { p.write(0xff) }
                    }
                }
                p.write(payload, at, take)
                out.write(p.toByteArray())
                at += take
            }
        }

        fun table(pid: Int, id: Int, body: ByteArray) {
            val length = body.size + 5 + 4
            val s = byteArrayOf(id.toByte(), (0xb0 or (length shr 8)).toByte(), length.toByte(), 0, 1, 0xc1.toByte(), 0, 0) + body
            put(pid, byteArrayOf(0) + s + ByteBuffer.allocate(4).putInt(crc(s)).array())
        }

        fun bytes(): ByteArray = out.toByteArray()

        private fun crc(b: ByteArray): Int {
            var c = -1
            for (x in b) {
                c = c xor (x.toInt() shl 24)
                repeat(8) { c = if (c < 0) (c shl 1) xor 0x04c11db7 else c shl 1 }
            }
            return c
        }
    }

    private fun pes(id: Int, timeUs: Long, data: ByteArray): ByteArray {
        val t = timeUs * 9 / 100
        val stamp = byteArrayOf(
            (0x21 or ((t shr 30).toInt() and 7 shl 1)).toByte(), (t shr 22).toByte(), (((t shr 15).toInt() and 0x7f shl 1) or 1).toByte(), (t shr 7).toByte(), (((t.toInt() and 0x7f) shl 1) or 1).toByte(),
        )
        val length = if (id == 0xe0) 0 else data.size + 8
        return byteArrayOf(0, 0, 1, id.toByte(), (length shr 8).toByte(), length.toByte(), 0x80.toByte(), 0x80.toByte(), 5) + stamp + data
    }

    /** Pictures and sounds as one piece of a broadcast, its clock starting at [startUs]. */
    fun ts(pictures: List<Frame>, sounds: List<Frame>, startUs: Long = 0): ByteArray {
        val ts = Ts()
        ts.table(0, 0, byteArrayOf(0, 1, 0xe1.toByte(), 0))
        var streams = ByteArray(0)
        if (pictures.isNotEmpty()) streams += byteArrayOf(0x1b, (0xe0 or (VIDEO shr 8)).toByte(), VIDEO.toByte(), 0xf0.toByte(), 0)
        if (sounds.isNotEmpty()) streams += byteArrayOf(0x0f, (0xe0 or (AUDIO shr 8)).toByte(), AUDIO.toByte(), 0xf0.toByte(), 0)
        ts.table(0x100, 2, byteArrayOf((0xe0 or (VIDEO shr 8)).toByte(), VIDEO.toByte(), 0xf0.toByte(), 0) + streams)
        for ((picture, f) in (pictures.map { true to it } + sounds.map { false to it }).sortedBy { it.second.timeUs }) {
            if (picture) ts.put(VIDEO, pes(0xe0, startUs + f.timeUs, f.data)) else ts.put(AUDIO, pes(0xc0, startUs + f.timeUs, adts(f.data)))
        }
        return ts.bytes()
    }

    /** [seconds] of picture and sound cut into pieces of [each] seconds. */
    fun tsPieces(seconds: Int, each: Int, delimited: Boolean = true, startUs: Long = 0, width: Int = 320): List<ByteArray> {
        val p = pictures(seconds * 25, 25, delimited, inBand = true, width = width)
        val s = sounds(soundsFor(seconds))
        return (0 until seconds step each).map { from ->
            val span = from * 1_000_000L until (from + each) * 1_000_000L
            ts(p.filter { it.timeUs in span }, s.filter { it.timeUs in span }, startUs)
        }
    }

    // ---- looked at again ----------------------------------------------------------------------

    class Seen(val pictures: List<Sample>, val sounds: List<Sample>, val picture: Format?, val sound: Format?)

    /** What is in [f], taken apart. */
    fun seen(f: File): Seen {
        val reel = FilesReel(listOf(f))
        val head = reel.open(0).use { s -> ByteArray(4_096).let { b -> b.copyOf(s.read(b, 0, b.size)) } }
        Demuxer(reel, Content.kindOf(head)).use { d ->
            val tracks = d.prepare()
            val p = mutableListOf<Sample>()
            val s = mutableListOf<Sample>()
            while (true) {
                val (t, x) = d.next(tracks) ?: break
                if (t.type == C.TRACK_TYPE_VIDEO) p += x else s += x
            }
            return Seen(p, s, tracks.firstOrNull { it.type == C.TRACK_TYPE_VIDEO }?.format, tracks.firstOrNull { it.type == C.TRACK_TYPE_AUDIO }?.format)
        }
    }
}
