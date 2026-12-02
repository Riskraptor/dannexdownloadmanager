package ke.co.kavangi.dannex.core

import ke.co.kavangi.dannex.downloads.Segment
import ke.co.kavangi.dannex.downloads.Segments
import ke.co.kavangi.dannex.downloads.SpeedLimiter
import ke.co.kavangi.dannex.player.Episodes
import ke.co.kavangi.dannex.player.Subtitles
import ke.co.kavangi.dannex.remote.PairingLink
import ke.co.kavangi.dannex.torrent.StreamPlanner
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The pure parts: the pairing link, the download planner, retry timing, streaming, the player's helpers. */
class PlanningTest {

    @Test
    fun the_pairing_link_with_its_pin() {
        val ca = "ab".repeat(32)
        val l = PairingLink.parse("https://192.168.1.20:8463/#pair=12345678&ca=$ca")!!
        assertEquals("192.168.1.20", l.host)
        assertEquals(8463, l.port)
        assertEquals("12345678", l.code)
        assertEquals(ca, l.caSha256)
        assertEquals("https://192.168.1.20:8463", l.baseUrl)
        // Older DDMs: no pin.
        assertNull(PairingLink.parse("https://10.0.0.5:8463/#pair=87654321")!!.caSha256)
        // IPv6, and words around the link (shared from a message).
        val v6 = PairingLink.parse("Pair with https://[fd00::2]:9000/#pair=11112222&ca=$ca please")!!
        assertEquals("fd00::2", v6.host)
        assertEquals("https://[fd00::2]:9000", v6.baseUrl)
        // The desktop's iroh id comes beside the pin.
        assertEquals("12345678", PairingLink.parse("https://h:1/#pair=12345678&ca=$ca&node=abc")!!.code)
    }

    @Test
    fun bad_pairing_links_are_refused() {
        assertNull(PairingLink.parse("https://192.168.1.20:8463/"))
        assertNull(PairingLink.parse("https://192.168.1.20:8463/#pair=1234"))
        assertNull(PairingLink.parse("https://192.168.1.20:8463/#pair=12345678&ca=nothex"))
        assertNull(PairingLink.parse("http-not-a-link"))
    }

    @Test
    fun a_typed_address_and_code() {
        val l = PairingLink.typed("192.168.1.20", "1234 5678")!!
        assertEquals(PairingLink.DEFAULT_PORT, l.port)
        assertEquals("12345678", l.code)
        assertEquals(9000, PairingLink.typed("https://pc.local:9000/", "12345678")!!.port)
        assertEquals("fd00::2", PairingLink.typed("[fd00::2]:8463", "12345678")!!.host)
        assertNull(PairingLink.typed("192.168.1.20", "123"))
        assertNull(PairingLink.typed("", "12345678"))
        assertEquals("AB:CD:EF", PairingLink.fingerprint("abcdef"))
    }

    @Test
    fun parts_are_planned_and_split() {
        assertEquals(listOf(Segment(0, -1)), Segments.plan(-1, 8, true))
        assertEquals(1, Segments.plan(100, 8, true).size)
        assertEquals(1, Segments.plan(10L shl 20, 8, false).size)
        val parts = Segments.plan(10L shl 20, 4, true)
        assertEquals(4, parts.size)
        assertEquals(0L, parts.first().start)
        assertEquals((10L shl 20) - 1, parts.last().end)
        // Parts touch end to end.
        parts.zipWithNext().forEach { (a, b) -> assertEquals(a.end + 1, b.start) }
        // A connection that finished takes half of the largest part left.
        val going = parts.mapIndexed { i, p -> if (i == 0) p.copy(done = p.end - p.start + 1) else p.copy(done = 1000) }
        val (split, at) = Segments.split(going)!!
        assertEquals(5, split.size)
        assertEquals(split[at].end, going[1].end)
        assertEquals(split[1].end + 1, split[at].start)
        assertEquals(Segments.done(going), Segments.done(split))
        // Not worth a connection: nothing split.
        assertNull(Segments.split(listOf(Segment(0, Segments.MIN_PART, done = 10))))
        assertEquals(split, Segments.decode(Segments.encode(split)))
        assertTrue(Segments.complete(listOf(Segment(0, 9, done = 10))))
        assertFalse(Segments.complete(listOf(Segment(0, -1, done = 10))))
    }

    @Test
    fun waits_double_up_to_a_minute() {
        assertEquals(listOf(0L, 2_000L, 4_000L, 8_000L, 16_000L, 32_000L, 60_000L, 60_000L), (0..7).map(Backoff::after))
    }

    @Test
    fun sizes_and_clocks() {
        assertEquals(1.5 to 2, Units.split(1_572_864))
        assertEquals(0, Units.digits(512.0, 0))
        assertEquals(2, Units.digits(1.25, 3))
        assertEquals(10L, Units.secondsLeft(100, 0, 10))
        assertNull(Units.secondsLeft(-1, 0, 10))
        assertEquals("1:02:03", Units.clock(3_723_000))
        assertEquals("2:03", Units.clock(123_000))
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    @Test
    fun the_speed_limit_holds_on_average() = runTest {
        val limiter = SpeedLimiter { currentTime * 1_000_000 }
        limiter.setLimitKbps(100)
        val start = currentTime
        // 500 KB at 100 KB/s: five seconds.
        repeat(5) { limiter.take(100 * 1024) }
        assertTrue("took ${currentTime - start} ms", currentTime - start in 4_900..5_100)
        limiter.setLimitKbps(0)
        val t = currentTime
        limiter.take(10 shl 20)
        assertEquals(t, currentTime)
    }

    @Test
    fun a_played_file_gets_its_ends_first() {
        val p = StreamPlanner.plan(firstPiece = 10, lastPiece = 109, readPiece = 50, pieceLength = 1 shl 20)
        assertEquals(10, p.head.first)
        assertEquals(109, p.tail.last)
        assertEquals(50, p.ahead.first)
        assertTrue(p.ahead.last <= 109)
        assertEquals(listOf(1 to 150, 2 to 300), StreamPlanner.deadlines(1..2))
        val have = setOf(0, 1, 2, 3)
        val a = StreamPlanner.availability({ it in have }, 0, 7, 2)
        assertEquals(1f, a[0])
        assertEquals(0f, a[1])
    }

    @Test
    fun the_next_episode_in_natural_order() {
        val names = listOf("Show S01E10.mkv", "Show S01E2.mkv", "Show S01E1.mkv", "Show S01E1.srt", "notes.txt")
        assertEquals("Show S01E2.mkv", Episodes.next("Show S01E1.mkv", names))
        assertEquals("Show S01E10.mkv", Episodes.next("Show S01E2.mkv", names))
        assertNull(Episodes.next("Show S01E10.mkv", names))
    }

    @Test
    fun subtitles_beside_a_video_the_chosen_language_first() {
        val names = listOf("Movie.mkv", "Movie.srt", "Movie.fr.srt", "Movie.eng.vtt", "Other.srt")
        val found = Subtitles.find("Movie.mkv", names, "en")
        assertEquals(listOf("Movie.eng.vtt", "Movie.fr.srt", "Movie.srt"), found.map { it.name })
        assertEquals("en", found.first().language)
        assertEquals("text/vtt", found.first().mime)
        assertNotNull(Subtitles.find("Movie.mkv", names, "fr").firstOrNull { it.language == "fr" })
    }
}
