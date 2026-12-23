package ke.co.kavangi.dannex.video

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.DataReader
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.ParsableByteArray
import androidx.media3.common.util.TimestampAdjuster
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.DefaultExtractorInput
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorInput
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.mkv.MatroskaExtractor
import androidx.media3.extractor.mp3.Mp3Extractor
import androidx.media3.extractor.mp4.FragmentedMp4Extractor
import androidx.media3.extractor.mp4.Mp4Extractor
import androidx.media3.extractor.ogg.OggExtractor
import androidx.media3.extractor.text.SubtitleParser
import androidx.media3.extractor.ts.AdtsExtractor
import androidx.media3.extractor.ts.DefaultTsPayloadReaderFactory
import androidx.media3.extractor.ts.TsExtractor
import java.io.Closeable
import java.io.EOFException
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile

/** Bytes that can be read from any place: a file, pieces one after another, parts of a file. */
interface Reel {
    /** All of it in bytes; -1: not known. */
    val length: Long

    fun open(at: Long): InputStream
}

/** Files read as one, in order. */
class FilesReel(private val files: List<File>) : Reel {
    private val ends = LongArray(files.size).also { e ->
        var n = 0L
        for (i in files.indices) {
            n += files[i].length()
            e[i] = n
        }
    }
    override val length: Long = ends.lastOrNull() ?: 0

    override fun open(at: Long): InputStream = object : InputStream() {
        private var i = ends.indexOfFirst { it > at }.let { if (it < 0) files.size else it }
        private var file: RandomAccessFile? = null
        private var skip = if (i < files.size) at - (if (i == 0) 0 else ends[i - 1]) else 0

        override fun read(): Int {
            val b = ByteArray(1)
            return if (read(b, 0, 1) < 0) -1 else b[0].toInt() and 0xff
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            while (true) {
                val f = file ?: run {
                    if (i >= files.size) return -1
                    RandomAccessFile(files[i], "r").also {
                        if (skip > 0) it.seek(skip)
                        skip = 0
                        file = it
                    }
                }
                val n = f.read(b, off, len)
                if (n > 0 || len == 0) return n
                f.close()
                file = null
                i++
            }
        }

        override fun close() {
            file?.close()
            file = null
        }
    }
}

/** A frame, or a moment of sound, as it is in its stream. */
class Sample(val timeUs: Long, val key: Boolean, val data: ByteArray)

/** The media is encrypted with a protection system (DRM): never attempted. */
class ProtectedMedia : IOException("this media is protected")

/** The streams hold nothing a file can be made of. */
class NotMedia(message: String) : IOException(message)

/**
 * A stream taken apart into its picture's and its sound's samples, without changing a byte of
 * them. Media3's extractors read the formats; this hands their samples on one at a time.
 */
@OptIn(UnstableApi::class)
class Demuxer(private val reel: Reel, private val kind: Kind) : Closeable {
    inner class Track(val type: Int) : TrackOutput {
        var format: Format? = null
            private set
        val samples = ArrayDeque<Sample>()
        private var buf = ByteArray(256 * 1024)
        private var start = 0
        private var end = 0

        override fun format(format: Format) {
            if (format.drmInitData != null) throw ProtectedMedia()
            if (this.format == null || samples.isEmpty() && this.format?.initializationData?.isEmpty() == true) this.format = format
        }

        private fun make(n: Int) {
            if (end + n <= buf.size) return
            val held = end - start
            val to = if (held + n > buf.size / 2) ByteArray(((held + n) * 2L).coerceAtMost(Int.MAX_VALUE - 16L).toInt()) else buf
            System.arraycopy(buf, start, to, 0, held)
            buf = to
            start = 0
            end = held
        }

        override fun sampleData(input: DataReader, length: Int, allowEndOfInput: Boolean, sampleDataPart: Int): Int {
            if (length == 0) return 0
            val want = minOf(length, 1 shl 20)
            make(want)
            val n = input.read(buf, end, want)
            if (n == C.RESULT_END_OF_INPUT) {
                if (allowEndOfInput) return C.RESULT_END_OF_INPUT
                throw EOFException()
            }
            end += n
            return n
        }

        override fun sampleData(data: ParsableByteArray, length: Int, sampleDataPart: Int) {
            make(length)
            data.readBytes(buf, end, length)
            end += length
        }

        override fun sampleMetadata(timeUs: Long, flags: Int, size: Int, offset: Int, cryptoData: TrackOutput.CryptoData?) {
            if (flags and C.BUFFER_FLAG_ENCRYPTED != 0 || cryptoData != null) throw ProtectedMedia()
            val to = end - offset
            val from = to - size
            if (from < start) throw IOException("a sample without its bytes")
            if (type == C.TRACK_TYPE_VIDEO || type == C.TRACK_TYPE_AUDIO) {
                var bytes = buf.copyOfRange(from, to)
                // Media3's reader, telling H.264 frames apart by their slices where nothing marks them,
                // ends a sample again at each part after a slice: a key frame's parameter sets would
                // come as frames of their own, holding no picture. They go with the picture after them.
                if (kind == Kind.TS && type == C.TRACK_TYPE_VIDEO && format?.sampleMimeType == MimeTypes.VIDEO_H264) {
                    held?.let { bytes = it + bytes }
                    held = null
                    if (!hasPicture(bytes)) {
                        held = bytes
                        start = to
                        return
                    }
                }
                samples.addLast(Sample(timeUs, flags and C.BUFFER_FLAG_KEY_FRAME != 0, bytes))
            }
            start = to
        }

        /** A TS's H.264 parts that came as a sample without a picture: put before the next one's. */
        var held: ByteArray? = null
    }

    private val tracks = LinkedHashMap<Int, Track>()

    /** The numbers of the packets a TS's pictures come in, from its first MB ([readHead]). */
    private var picturePids: Set<Int> = emptySet()
    private var known = false
    private var seekMap: SeekMap? = null
    private var ended = false
    private val holder = PositionHolder()
    private var stream: InputStream? = null
    private lateinit var input: ExtractorInput
    private val extractor: Extractor

    init {
        try {
            reopen(0)
            extractor = extractorFor()
            extractor.init(object : ExtractorOutput {
                override fun track(id: Int, type: Int): TrackOutput = tracks.getOrPut(id) { Track(type) }
                override fun endTracks() {
                    known = true
                }

                override fun seekMap(seekMap: SeekMap) {
                    this@Demuxer.seekMap = seekMap
                }
            })
        } catch (e: Throwable) {
            close()
            throw e
        }
    }

    private companion object {
        const val TS_PACKET = 188

        /** Whether an H.264 sample (a start code before each part) holds a slice of a picture, not only its sets and notes. */
        fun hasPicture(b: ByteArray): Boolean {
            var i = 0
            while (i + 3 < b.size) {
                if (b[i].toInt() == 0 && b[i + 1].toInt() == 0 && b[i + 2].toInt() == 1) {
                    if ((b[i + 3].toInt() and 0x1f) in 1..5) return true
                    i += 3
                } else {
                    i++
                }
            }
            return false
        }
        const val SYNC: Byte = 0x47

        /**
         * A picture's frame begun: no time, no length, and one byte of header room holding 0, the
         * byte it is read over (see [closing]).
         */
        val EMPTY_START = byteArrayOf(0, 0, 1, 0xe0.toByte(), 0, 0, 0x80.toByte(), 0, 1, 0)
    }

    private fun extractorFor(): Extractor = when (kind) {
        Kind.TS -> TsExtractor(
            // As a list's pieces: read front to back, its length never looked for at its end.
            TsExtractor.MODE_HLS, TsExtractor.FLAG_EMIT_RAW_SUBTITLE_DATA, SubtitleParser.Factory.UNSUPPORTED,
            TimestampAdjuster(TimestampAdjuster.MODE_NO_OFFSET),
            DefaultTsPayloadReaderFactory(
                // Frames told apart by their own headers only where nothing else marks them: where something does, each would come twice.
                (if (readHead()) 0 else DefaultTsPayloadReaderFactory.FLAG_DETECT_ACCESS_UNITS) or DefaultTsPayloadReaderFactory.FLAG_ALLOW_NON_IDR_KEYFRAMES or
                    DefaultTsPayloadReaderFactory.FLAG_IGNORE_SPLICE_INFO_STREAM,
            ),
            TsExtractor.DEFAULT_TIMESTAMP_SEARCH_BYTES,
        )
        Kind.MP4 -> {
            val whole = Mp4Extractor(SubtitleParser.Factory.UNSUPPORTED, Mp4Extractor.FLAG_EMIT_RAW_SUBTITLE_DATA or Mp4Extractor.FLAG_DISABLE_ARTWORK_METADATA)
            val plain = runCatching { whole.sniff(input) }.getOrDefault(false)
            reopen(0)
            if (plain) whole else FragmentedMp4Extractor(SubtitleParser.Factory.UNSUPPORTED, FragmentedMp4Extractor.FLAG_EMIT_RAW_SUBTITLE_DATA or FragmentedMp4Extractor.FLAG_MERGE_FRAGMENTED_SIDX)
        }
        Kind.WEBM -> MatroskaExtractor(SubtitleParser.Factory.UNSUPPORTED, MatroskaExtractor.FLAG_EMIT_RAW_SUBTITLE_DATA)
        Kind.ADTS -> AdtsExtractor()
        Kind.MP3 -> Mp3Extractor()
        Kind.OGG -> OggExtractor()
        Kind.AC3, Kind.UNKNOWN -> throw NotMedia("not a kind of media DDM takes apart")
    }

    /**
     * Reads a stream of packets' first MB: whether it marks where each H.264 frame begins (an
     * access unit delimiter), and the numbers of the packets its pictures come in ([picturePids]).
     */
    private fun readHead(): Boolean {
        val b = ByteArray(1 shl 20)
        val n = reel.open(0).use { s ->
            var got = 0
            while (got < b.size) {
                val k = s.read(b, got, b.size - got)
                if (k < 0) break
                got += k
            }
            got
        }
        val pids = HashSet<Int>()
        var p = (0 until minOf(n, TS_PACKET)).firstOrNull { i -> b[i] == SYNC && (i + TS_PACKET >= n || b[i + TS_PACKET] == SYNC) } ?: n
        while (p + TS_PACKET <= n && b[p] == SYNC) {
            val fields = b[p + 3].toInt() shr 4 and 3
            if (b[p + 1].toInt() and 0x40 != 0 && fields and 1 != 0) {
                // The start of a frame of a picture (00 00 01 E0-EF), after the packet's own fields if any.
                val at = p + 4 + if (fields and 2 != 0) 1 + (b[p + 4].toInt() and 0xff) else 0
                if (at + 4 <= p + TS_PACKET && b[at].toInt() == 0 && b[at + 1].toInt() == 0 && b[at + 2].toInt() == 1 && b[at + 3].toInt() and 0xf0 == 0xe0) {
                    pids += (b[p + 1].toInt() and 0x1f shl 8) or (b[p + 2].toInt() and 0xff)
                }
            }
            p += TS_PACKET
        }
        picturePids = pids
        return (0 until n - 4).any { i -> b[i + 2].toInt() == 1 && b[i].toInt() == 0 && b[i + 1].toInt() == 0 && b[i + 3].toInt() == 9 && b[i + 4].toInt() and 0x1f == 0x10 }
    }

    private fun reopen(at: Long) {
        stream?.close()
        val s = reel.open(at)
        stream = s
        var tail: ByteArray? = null
        var tailAt = 0
        val reader = DataReader { b, off, n ->
            val got = if (tail == null) s.read(b, off, n) else -1
            if (got >= 0 || kind != Kind.TS) return@DataReader if (got < 0) C.RESULT_END_OF_INPUT else got
            val t = tail ?: closing().also { tail = it }
            if (tailAt >= t.size) return@DataReader C.RESULT_END_OF_INPUT
            val k = minOf(n, t.size - tailAt)
            System.arraycopy(t, tailAt, b, off, k)
            tailAt += k
            k
        }
        // A broadcast's length isn't given: with it, its reader would go looking for its end.
        input = DefaultExtractorInput(reader, at, if (reel.length >= 0 && kind != Kind.TS) reel.length else C.LENGTH_UNSET.toLong())
    }

    /**
     * After a broadcast's last packet: one more for each picture, beginning the next of its frames
     * and holding nothing. Media3's reader, read as a list's pieces, hands a picture's last frame on
     * at the very end only if the header it read last still reads as one; the frame's time, read
     * into the same room, spoils it. This header has no time, and its one byte of header room is
     * read over its first byte with the same 0. Without it every stretch would lose its last frame.
     * (Its track numbers are no help here: read as a list's pieces, Media3 numbers a track by its
     * kind, not by its packets.)
     */
    private fun closing(): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        for (pid in picturePids) {
            if (pid !in 0x10 until 0x1fff) continue
            val p = ByteArray(TS_PACKET) { 0xff.toByte() }
            p[0] = SYNC
            p[1] = (0x40 or (pid shr 8)).toByte()
            p[2] = pid.toByte()
            // Room filled up to the beginning of the frame: nothing of it is read as a picture.
            p[3] = 0x30
            p[4] = (TS_PACKET - 5 - EMPTY_START.size).toByte()
            p[5] = 0
            System.arraycopy(EMPTY_START, 0, p, TS_PACKET - EMPTY_START.size, EMPTY_START.size)
            out.write(p)
        }
        return out.toByteArray()
    }

    /** Reads on a little; false at the end. */
    private fun step(): Boolean {
        if (ended) return false
        val r = try {
            extractor.read(input, holder)
        } catch (_: EOFException) {
            // A stream cut off (a recording, the last piece): what came before its end is good.
            Extractor.RESULT_END_OF_INPUT
        } catch (e: RuntimeException) {
            // Bytes no reader of this kind can follow.
            throw NotMedia(e.message ?: "can't be read")
        }
        when (r) {
            Extractor.RESULT_SEEK -> reopen(holder.position)
            Extractor.RESULT_END_OF_INPUT -> {
                ended = true
                return false
            }
        }
        return true
    }

    /** The picture's and the sound's track, once what they are is known. */
    fun prepare(): List<Track> {
        fun ready() = known && tracks.values.filter { it.type == C.TRACK_TYPE_VIDEO || it.type == C.TRACK_TYPE_AUDIO }.let { all -> all.isNotEmpty() && all.all { it.format != null } }
        while (!ready()) {
            // A track named in a TS's table that never comes (no sound after all) isn't waited for beyond a few seconds of the others.
            if (known && tracks.values.any { it.format != null && it.samples.size > 400 }) break
            if (!step()) break
        }
        val media = tracks.values.filter { it.format != null && (it.type == C.TRACK_TYPE_VIDEO || it.type == C.TRACK_TYPE_AUDIO) }
        val picture = media.firstOrNull { it.type == C.TRACK_TYPE_VIDEO }
        val sound = media.firstOrNull { it.type == C.TRACK_TYPE_AUDIO }
        chosen = listOfNotNull(picture, sound)
        for (t in tracks.values) if (t !in chosen) t.samples.clear()
        return chosen
    }

    private var chosen: List<Track> = emptyList()

    /** Where the bytes for [timeUs] begin and the first frame there, when the stream can be read from its middle. */
    fun placeOf(timeUs: Long): SeekMap.SeekPoints? {
        var n = 0
        while (seekMap == null && n++ < 10_000) if (!step()) break
        return seekMap?.takeIf { it.isSeekable }?.getSeekPoints(timeUs)
    }

    /** Goes to the frame everything at [timeUs] can be shown from. */
    fun seek(timeUs: Long): Boolean {
        val p = placeOf(timeUs)?.first ?: return false
        extractor.seek(p.position, timeUs)
        reopen(p.position)
        tracks.values.forEach {
            it.samples.clear()
            it.held = null
        }
        ended = false
        return true
    }

    /** The next sample in the order of the stream, or null at its end; only of [of]'s tracks. */
    fun next(of: List<Track>): Pair<Track, Sample>? {
        while (true) {
            // One waiting sample a track keeps memory small and the order as it came.
            val t = of.filter { it.samples.isNotEmpty() }.minByOrNull { it.samples.first().timeUs }
            val other = of.any { it.samples.isEmpty() }
            if (t != null && (!other || t.samples.size > 64 || ended)) return t to t.samples.removeFirst()
            if (!step()) {
                val last = of.filter { it.samples.isNotEmpty() }.minByOrNull { it.samples.first().timeUs } ?: return null
                return last to last.samples.removeFirst()
            }
            for (x in tracks.values) if (x !in of) x.samples.clear()
        }
    }

    override fun close() {
        runCatching { stream?.close() }
        stream = null
    }
}

/** What a sample's kind is called in the app's own words. */
@OptIn(UnstableApi::class)
internal fun familyOf(f: Format): Codec.Family = when (f.sampleMimeType) {
    MimeTypes.VIDEO_H264 -> Codec.Family.H264
    MimeTypes.VIDEO_H265 -> Codec.Family.H265
    MimeTypes.VIDEO_DOLBY_VISION -> Codec.Family.DOLBY_VISION
    MimeTypes.VIDEO_VP8 -> Codec.Family.VP8
    MimeTypes.VIDEO_VP9 -> Codec.Family.VP9
    MimeTypes.VIDEO_AV1 -> Codec.Family.AV1
    MimeTypes.VIDEO_MP4V -> Codec.Family.MPEG4
    MimeTypes.AUDIO_AAC -> Codec.Family.AAC
    MimeTypes.AUDIO_OPUS -> Codec.Family.OPUS
    MimeTypes.AUDIO_VORBIS -> Codec.Family.VORBIS
    MimeTypes.AUDIO_MPEG, MimeTypes.AUDIO_MPEG_L1, MimeTypes.AUDIO_MPEG_L2 -> Codec.Family.MP3
    MimeTypes.AUDIO_AC3 -> Codec.Family.AC3
    MimeTypes.AUDIO_E_AC3, MimeTypes.AUDIO_E_AC3_JOC -> Codec.Family.EAC3
    MimeTypes.AUDIO_FLAC -> Codec.Family.FLAC
    else -> Codec.Family.UNKNOWN
}
