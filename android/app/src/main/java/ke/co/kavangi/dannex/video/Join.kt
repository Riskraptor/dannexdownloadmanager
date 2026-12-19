package ke.co.kavangi.dannex.video

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi
import androidx.media3.muxer.BufferInfo
import androidx.media3.muxer.Mp4Muxer
import androidx.media3.muxer.Muxer
import androidx.media3.muxer.MuxerException
import androidx.media3.muxer.OggMuxer
import androidx.media3.muxer.SeekableMuxerOutput
import androidx.media3.muxer.WebmMuxer
import ke.co.kavangi.dannex.downloads.DownloadFiles
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel

/** A stream's stretch between two breaks: read with one header, its clock running on. */
class Stretch(
    val reel: Reel,
    val kind: Kind,
    /** How long it plays by its list, in ms (the longest decides which kind the file is). */
    val ms: Long = 0,
    /** What its clock shows where it begins, when its samples don't say it (a packed sound's tag), in µs. */
    val clockUs: Long = 0,
)

/** One stream of a video: its stretches in order (null: none where another stream has one), and what is taken of them. */
class Strand(
    val stretches: List<Stretch?>,
    val picture: Boolean = true,
    val sound: Boolean = true,
    /** Its samples' clock is the video's own (a whole file): it can be read from its middle. */
    val clock: Boolean = false,
    /** Where its first stretch begins in the video, in µs, when its clock doesn't say it. */
    val startUs: Long = 0,
)

/** The phone's storage took no more of the file being written. */
class NotSaved(cause: Throwable) : IOException(cause)

/** Its picture and its sound are kinds that fit in no file DDM writes. */
class CantJoin(val picture: Codec.Family, val sound: Codec.Family) : IOException("${picture.label} and ${sound.label} fit in no file together")

/**
 * Streams put together into one file without changing a frame: what they hold is taken apart
 * ([Demuxer]) and written by Media3's muxers, in order of time, picture and sound side by side.
 * Breaks in a stream (advertisements, a recording's gaps) are closed up.
 */
@OptIn(UnstableApi::class)
object Join {
    /** What to make: all of it, or only the part from [fromUs] on ([toUs] 0: to the end). */
    class Ask(
        val strands: List<Strand>,
        /** Only the sound, in a file of its own. */
        val soundOnly: Boolean = false,
        val fromUs: Long = 0,
        val toUs: Long = 0,
        val report: (Long) -> Unit = {},
        val stopped: () -> Boolean = { false },
    )

    private class Lane(val strand: Int, val demuxer: Demuxer, val track: Demuxer.Track, val clockUs: Long)

    /** The lanes of stretch [i] of every strand: one picture, one sound. */
    private fun lanes(ask: Ask, i: Int): List<Lane> {
        val open = mutableListOf<Demuxer>()
        try {
            val out = mutableListOf<Lane>()
            for ((s, strand) in ask.strands.withIndex()) {
                val st = strand.stretches.getOrNull(i) ?: continue
                val d = Demuxer(st.reel, st.kind)
                open += d
                for (t in d.prepare()) {
                    val picture = t.type == C.TRACK_TYPE_VIDEO
                    val wanted = if (picture) strand.picture && !ask.soundOnly else strand.sound
                    if (wanted && out.none { it.track.type == t.type }) out += Lane(s, d, t, st.clockUs)
                }
            }
            open.filter { d -> out.none { it.demuxer === d } }.forEach { it.close() }
            return out
        } catch (e: Throwable) {
            open.forEach { it.close() }
            throw e
        }
    }

    private fun List<Lane>.close() = map { it.demuxer }.distinct().forEach { it.close() }
    private fun List<Lane>.picture() = firstOrNull { it.track.type == C.TRACK_TYPE_VIDEO }?.track?.format
    private fun List<Lane>.sound() = firstOrNull { it.track.type == C.TRACK_TYPE_AUDIO }?.track?.format

    /** The picture's format, with what only its first frame says of it. */
    private fun told(lanes: List<Lane>): Format? {
        val l = lanes.firstOrNull { it.track.type == C.TRACK_TYPE_VIDEO } ?: return null
        val f = l.track.format ?: return null
        if (!Headers.missing(f)) return f
        return l.demuxer.next(listOf(l.track))?.let { (_, s) -> Headers.from(f, s.data) } ?: f
    }

    /** What must be the same for two stretches to go into one file: their kinds, and the sound's shape. */
    private fun shape(picture: Format?, sound: Format?) = "${picture?.sampleMimeType} ${sound?.sampleMimeType} ${sound?.sampleRate} ${sound?.channelCount}"

    /** The file [picture] and [sound] go into. */
    fun container(picture: Format?, sound: Format?): Container {
        val p = picture?.let(::familyOf)
        val s = sound?.let(::familyOf)
        return when {
            p == null && s == null -> throw NotMedia("neither a picture nor a sound")
            p == null -> when (s) {
                Codec.Family.AAC -> Container.M4A
                Codec.Family.OPUS -> Container.OPUS
                Codec.Family.VORBIS -> Container.OGG
                else -> throw CantJoin(Codec.Family.UNKNOWN, s!!)
            }
            s == null -> when (p) {
                Codec.Family.VP8, Codec.Family.VP9 -> Container.WEBM
                Codec.Family.UNKNOWN -> throw CantJoin(p, Codec.Family.UNKNOWN)
                else -> Container.MP4
            }
            s == Codec.Family.UNKNOWN || p == Codec.Family.UNKNOWN -> throw CantJoin(p, s)
            else -> Offers.joined(p, s) ?: throw CantJoin(p, s)
        }
    }

    /** What [ask] becomes, its streams' beginnings looked at and nothing written. */
    fun look(ask: Ask): Container {
        val main = mainStretch(ask)
        val l = lanes(ask, main)
        try {
            return container(l.picture(), l.sound())
        } finally {
            l.close()
        }
    }

    private fun count(ask: Ask) = ask.strands.maxOf { it.stretches.size }

    /** The stretch whose kind is the longest shown: what the file is made for (not the advertisement before it). */
    private fun mainStretch(ask: Ask): Int {
        val n = count(ask)
        if (n == 1) return 0
        val lengths = LinkedHashMap<String, Long>()
        val first = LinkedHashMap<String, Int>()
        for (i in 0 until n) {
            val l = try {
                lanes(ask, i)
            } catch (_: NotMedia) {
                continue
            }
            val key = shape(l.picture(), l.sound())
            l.close()
            lengths[key] = (lengths[key] ?: 0) + (ask.strands.maxOf { it.stretches.getOrNull(i)?.ms ?: 0 }).coerceAtLeast(1)
            first.getOrPut(key) { i }
        }
        return first[lengths.maxByOrNull { it.value }?.key ?: throw NotMedia("nothing in its pieces")]!!
    }

    /** Puts [ask]'s streams into [out]; the file's kind. [out] is left open. */
    fun write(ask: Ask, out: FileChannel): Container {
        val n = count(ask)
        val main = mainStretch(ask)
        val head = lanes(ask, main)
        val (picture, sound) = try {
            told(head) to head.sound()
        } finally {
            head.close()
        }
        val container = container(picture, sound)
        val exact = container == Container.MP4 || container == Container.M4A
        val muxer = muxer(container, out)
        var closed = false
        try {
            val pictureId = picture?.let { muxer.addTrack(clean(it, container)) } ?: -1
            val soundId = sound?.let { muxer.addTrack(clean(it, container)) } ?: -1
            val cut = Cut(ask.fromUs, ask.toUs, exact)
            var cursor = ask.strands.minOf { if (it.clock) 0 else it.startUs }
            var written = 0L
            for (i in 0 until n) {
                if (cut.over) break
                val lanes = try {
                    lanes(ask, i)
                } catch (e: NotMedia) {
                    if (n == 1) throw e
                    continue
                }
                try {
                    if (n > 1 && shape(lanes.picture(), lanes.sound()) != shape(picture, sound)) continue
                    val csd = lanes.picture()?.takeIf { p -> picture != null && !same(p, picture) }?.let(::inBand)
                    val end = stretch(ask, cut, lanes, cursor, i == 0, csd) { l, s, at ->
                        val id = if (l.track.type == C.TRACK_TYPE_VIDEO) pictureId else soundId
                        muxer.writeSampleData(id, ByteBuffer.wrap(s), BufferInfo(at.timeUs, s.size, if (at.key) C.BUFFER_FLAG_KEY_FRAME else 0))
                        written++
                    }
                    cursor = maxOf(cursor, end)
                } finally {
                    lanes.close()
                }
            }
            if (written == 0L) throw NotMedia("nothing in its pieces")
            closed = true
            muxer.close()
            return container
        } catch (e: MuxerException) {
            throw (e.cause as? IOException) ?: IOException(e)
        } catch (e: RuntimeException) {
            // A format the writer refuses (a header it can't read): what came is good, and stays.
            throw CantJoin(picture?.let(::familyOf) ?: Codec.Family.UNKNOWN, sound?.let(::familyOf) ?: Codec.Family.UNKNOWN).apply { initCause(e) }
        } finally {
            if (!closed) runCatching { muxer.close() }
        }
    }

    private class At(val timeUs: Long, val key: Boolean)

    /** What is taken of the whole, and where the file began in it: carried from stretch to stretch. */
    private class Cut(val fromUs: Long, val toUs: Long, val exact: Boolean) {
        val part = fromUs > 0 || toUs > 0

        /** The place the file's own clock starts at. Without a way to begin before the beginning (WebM, Ogg): the first whole frame's. */
        var start: Long? = if (exact || !part) fromUs else null
        var over = false
    }

    /** One stretch's samples in order of time, put at [cursor] on; where it ends. */
    private fun stretch(ask: Ask, cut: Cut, lanes: List<Lane>, cursor: Long, first: Boolean, csd: ByteArray?, put: (Lane, ByteArray, At) -> Unit): Long {
        val demuxers = lanes.map { it.demuxer }.distinct()
        val strands = demuxers.map { d -> ask.strands[lanes.first { it.demuxer === d }.strand] }
        // Far into a file: straight to the frame before the part's beginning.
        if (cut.fromUs > 0) for ((i, d) in demuxers.withIndex()) if (strands[i].clock) d.seek(cut.fromUs)
        val waiting = arrayOfNulls<Pair<Demuxer.Track, Sample>>(demuxers.size)
        val tracks = demuxers.map { d -> lanes.filter { it.demuxer === d }.map { it.track } }
        fun fill(i: Int) {
            waiting[i] = demuxers[i].next(tracks[i])
        }
        for (i in demuxers.indices) fill(i)
        fun lane(t: Demuxer.Track) = lanes.first { it.track === t }
        fun raw(i: Int) = waiting[i]?.let { (t, s) -> s.timeUs + lane(t).clockUs }
        if (demuxers.indices.all { waiting[it] == null }) return cursor
        // What is taken off each one's clock for its place in the video: the same for all, or,
        // where their clocks have nothing to do with each other, so that each begins at its place.
        val ahead = demuxers.indices.map { i -> if (strands[i].clock) null else raw(i)?.let { it - if (first) strands[i].startUs else cursor } }
        val least = ahead.filterNotNull().minOrNull() ?: 0
        val together = (ahead.filterNotNull().maxOrNull() ?: 0) - least < APART_US
        val base = LongArray(demuxers.size) { i -> if (strands[i].clock) 0 else if (together) least else ahead[i] ?: 0 }
        val hasPicture = lanes.any { it.track.type == C.TRACK_TYPE_VIDEO }
        val done = BooleanArray(lanes.size)
        val behind = LongArray(lanes.size) { Long.MIN_VALUE }
        val lastAt = LongArray(lanes.size) { Long.MIN_VALUE }
        val step = LongArray(lanes.size)
        // Frames shown after the part's end: needed only where one shown before it follows them.
        val late = mutableListOf<() -> Unit>()
        var end = cursor
        var count = 0
        while (!done.all { it }) {
            if (count++ and 0xff == 0 && ask.stopped()) throw Stopped()
            val i = demuxers.indices.filter { waiting[it] != null }.minByOrNull { raw(it)!! - base[it] } ?: break
            val (track, s) = waiting[i]!!
            fill(i)
            val l = lane(track)
            val li = lanes.indexOf(l)
            if (done[li]) continue
            val video = track.type == C.TRACK_TYPE_VIDEO
            val at = s.timeUs + l.clockUs - base[i]
            if (lastAt[li] != Long.MIN_VALUE && at > lastAt[li]) step[li] = if (step[li] == 0L) at - lastAt[li] else minOf(step[li], at - lastAt[li])
            if (at > lastAt[li]) lastAt[li] = at
            end = maxOf(end, lastAt[li] + step[li])
            val after = cut.toUs > 0 && at >= cut.toUs
            if (after) {
                // Frames shown before the end may still come after one shown behind it, until those behind it go on.
                if (!video || behind[li] != Long.MIN_VALUE && at > behind[li]) {
                    done[li] = true
                    cut.over = done.all { it }
                    continue
                }
                behind[li] = at
            }
            val start = cut.start ?: run {
                // The picture's first whole frame decides; a sound alone starts where it is asked to.
                if (if (hasPicture) !video || !s.key else at < cut.fromUs) return@run null
                cut.start = at
                at
            } ?: continue
            // A sound's moments before the part are left out; the picture's are needed to draw its first frame.
            if (cut.part && !video && at + 5_000 < start) continue
            val time = at - start - if (cut.exact && !video) primingUs(track.format) else 0
            val one = { put(l, if (video && s.key && csd != null) csd + s.data else s.data, At(if (cut.exact) time else time.coerceAtLeast(0), s.key || !video)) }
            if (after) {
                late += one
                continue
            }
            if (video) {
                late.forEach { it() }
                late.clear()
            }
            one()
            if (count and 0x3f == 0) ask.report(time.coerceAtLeast(0))
        }
        return end
    }

    /** Joining was stopped (the download paused, or removed). */
    class Stopped : IOException("stopped")

    private const val APART_US = 10_000_000L

    /** Silence an encoder puts before a sound's beginning, as its file tells it: not played. */
    private fun primingUs(f: Format?): Long {
        if (f == null || familyOf(f) != Codec.Family.AAC || f.encoderDelay <= 0 || f.sampleRate <= 0) return 0
        return f.encoderDelay * 1_000_000L / f.sampleRate
    }

    private fun same(a: Format, b: Format) = a.initializationData.size == b.initializationData.size && a.initializationData.indices.all { a.initializationData[it].contentEquals(b.initializationData[it]) }

    /** A later stretch's own parameters, put before its key frames (H.264 and H.265 allow it). */
    private fun inBand(f: Format): ByteArray? {
        val k = familyOf(f)
        if (k != Codec.Family.H264 && k != Codec.Family.H265) return null
        return f.initializationData.fold(ByteArray(0)) { a, b -> a + b }.takeIf { it.isNotEmpty() }
    }

    /** What the writers need of a format, without what belongs to the old file (its own track ids, its tags). */
    private fun clean(f: Format, container: Container): Format = f.buildUpon().setMetadata(null).setId(null as String?).setLabel(null).apply {
        if (container != Container.WEBM) return@apply
        // WebM's writer wants a language said, and writes a depth for compressed sounds too: none, not a wrong one.
        if (f.language == null) setLanguage(C.LANGUAGE_UNDETERMINED)
        if (f.pcmEncoding == Format.NO_VALUE) setPcmEncoding(C.ENCODING_INVALID)
    }.build()

    private fun muxer(container: Container, out: FileChannel): Muxer {
        val target = Target(out)
        return when (container) {
            Container.WEBM -> WebmMuxer.Builder(target).setSampleCopyEnabled(false).build()
            Container.OPUS, Container.OGG -> OggMuxer.Builder(target).build()
            else -> Mp4Muxer.Builder(target).setSampleCopyingEnabled(false).build()
        }
    }

    /** The download's part as the writers use it; closing it is the download's own business. */
    private class Target(private val c: FileChannel) : SeekableMuxerOutput {
        override fun getPosition() = c.position()
        override fun setPosition(position: Long) {
            c.position(position)
        }

        override fun getSize() = c.size()
        override fun truncate(size: Long) {
            c.truncate(size)
        }

        override fun write(src: ByteBuffer): Int = onDisk {
            var n = 0
            while (src.hasRemaining()) n += c.write(src)
            n
        }

        override fun isOpen() = c.isOpen
        override fun close() = Unit
    }

    /** The phone's storage failing told apart from a stream that can't be read. */
    inline fun <T> onDisk(block: () -> T): T = try {
        block()
    } catch (e: java.nio.channels.ClosedByInterruptException) {
        throw e
    } catch (e: DownloadFiles.NoRoom) {
        throw e
    } catch (e: IOException) {
        val m = e.message.orEmpty()
        if (m.contains("ENOSPC") || m.contains("No space left", true)) throw DownloadFiles.NoRoom(false, m)
        if (m.contains("EFBIG") || m.contains("File too large", true)) throw DownloadFiles.NoRoom(true, m)
        throw NotSaved(e)
    }

    /** Pieces written one after another as they are: for a stream whose kinds only its own file holds. */
    fun append(files: List<File>, out: FileChannel, stopped: () -> Boolean, report: (Long) -> Unit = {}): Long {
        var n = 0L
        for (f in files) {
            if (stopped()) throw Stopped()
            java.io.RandomAccessFile(f, "r").use { r ->
                val c = r.channel
                var at = 0L
                while (at < c.size()) at += onDisk { c.transferTo(at, c.size() - at, out) }
                n += at
            }
            report(n)
        }
        return n
    }
}
