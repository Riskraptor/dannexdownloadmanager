package ke.co.kavangi.dannex.video

import androidx.media3.common.C
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.io.RandomAccessFile

/** Streams put together without a download around them. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class JoinTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private fun file(f: File, picture: Boolean = true, sound: Boolean = true, clock: Boolean = false) =
        Strand(listOf(Stretch(FilesReel(listOf(f)), Content.kindOf(f.readBytes().copyOf(4_096)))), picture, sound, clock)

    private fun join(vararg of: Strand, toUs: Long = 0): Pair<Container, File> {
        val made = tmp.newFile()
        return RandomAccessFile(made, "rw").use { Join.write(Join.Ask(of.toList(), toUs = toUs), it.channel) } to made
    }

    private fun vp9(n: Int) = MadeMedia.pictures(n).map {
        val head = byteArrayOf(if (it.key) 0x82.toByte() else 0x86.toByte(), 0x49, 0x83.toByte(), 0x42, 0, 0x13, 0xf0.toByte(), 0x0e, 0xf6.toByte())
        MadeMedia.Frame(it.timeUs, it.key, head + it.data.copyOfRange(8, 100))
    }

    @Test
    fun a_part_keeps_a_later_frame_only_where_an_earlier_one_needs_it() {
        // As they are stored: each third one first, then the two shown before it that are drawn from it.
        val order = listOf(0) + (3..21 step 3).flatMap { listOf(it, it - 2, it - 1) }
        val plain = MadeMedia.pictures(22)
        val f = MadeMedia.mp4(tmp.newFile(), MadeMedia.h264() to order.map { plain[it] })
        fun kept(to: Int) = MadeMedia.seen(join(file(f, clock = true), toUs = to * MadeMedia.FRAME_US).second).pictures.map { (it.timeUs / MadeMedia.FRAME_US).toInt() }
        assertEquals(listOf(0, 3, 1, 2), kept(3))
        assertEquals(listOf(0, 3, 1, 2, 6, 4), kept(5))
        assertEquals(listOf(0, 3, 1, 2, 6, 4, 5), kept(6))
    }

    @Test
    fun a_broadcasts_piece_keeps_its_last_frame() {
        for (delimited in listOf(true, false)) {
            val f = tmp.newFile().apply { writeBytes(MadeMedia.tsPieces(2, 2, delimited)[0]) }
            Demuxer(FilesReel(listOf(f)), Kind.TS).use { d ->
                val tracks = d.prepare()
                val all = generateSequence { d.next(tracks) }.toList()
                val pictures = all.filter { it.first.type == C.TRACK_TYPE_VIDEO }.map { it.second.timeUs }
                assertEquals("delimited $delimited", 50, pictures.size)
                assertEquals(49 * MadeMedia.FRAME_US, pictures.last())
                assertEquals(MadeMedia.soundsFor(2), all.size - pictures.size)
            }
        }
    }

    @Test
    fun vp9_that_says_nothing_of_itself_goes_into_an_mp4() {
        val bare = MadeMedia.vp9.buildUpon().setLanguage("en").setInitializationData(emptyList()).build()
        val picture = MadeMedia.webm(tmp.newFile(), bare to vp9(50))
        val sound = MadeMedia.mp4(tmp.newFile(), MadeMedia.aac to MadeMedia.sounds(MadeMedia.soundsFor(2)))
        val (kind, f) = join(file(picture, sound = false), file(sound, picture = false))
        assertEquals(Container.MP4, kind)
        val seen = MadeMedia.seen(f)
        assertEquals(50, seen.pictures.size)
        assertEquals(MadeMedia.soundsFor(2), seen.sounds.size)
        assertEquals(Codec.Family.VP9, familyOf(seen.picture!!))
    }

    @Test
    fun what_a_first_frame_says() {
        val v = MadeMedia.vp9.buildUpon().setInitializationData(emptyList()).build()
        assertTrue(Headers.missing(v))
        assertFalse(Headers.missing(MadeMedia.vp9))
        val frames = vp9(2)
        assertArrayEquals(byteArrayOf(1, 1, 0, 2, 1, 20, 3, 1, 8, 4, 1, 1), Headers.from(v, frames[0].data).initializationData.single())
        // Profile 2, ten bits.
        assertArrayEquals(
            byteArrayOf(1, 1, 2, 2, 1, 20, 3, 1, 10, 4, 1, 1), Headers.from(v, byteArrayOf(0x92.toByte(), 0x49, 0x83.toByte(), 0x42, 0x20, 0, 0)).initializationData.single(),
        )
        // Not a whole frame: nothing is made up.
        assertSame(v, Headers.from(v, frames[1].data))

        val h = MadeMedia.h264().buildUpon().setInitializationData(emptyList()).build()
        assertTrue(Headers.missing(h))
        val found = Headers.from(h, MadeMedia.pictures(1, delimited = true, inBand = true)[0].data)
        val told = MadeMedia.h264().initializationData
        assertEquals(2, found.initializationData.size)
        for (i in 0..1) assertArrayEquals(told[i], found.initializationData[i])
        assertFalse(Headers.missing(found))
    }
}
