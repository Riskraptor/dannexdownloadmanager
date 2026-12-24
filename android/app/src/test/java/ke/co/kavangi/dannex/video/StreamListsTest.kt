package ke.co.kavangi.dannex.video

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** HLS and DASH lists: qualities, pieces, keys, byte ranges, headers, breaks, and what is protected. */
class StreamListsTest {
    private val at = "https://cdn.example/a/b/list.m3u8?t=1"

    private fun media(text: String) = (Hls.read(text.trimIndent(), at) as HlsList.Media).list

    @Test
    fun qualities_with_their_sounds() {
        val m = Hls.read(
            """
            #EXTM3U
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="English",LANGUAGE="en",DEFAULT=YES,CHANNELS="2",URI="en/a.m3u8"
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="Deutsch",LANGUAGE="de",URI="de/a.m3u8"
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",NAME="English, plain",LANGUAGE="en",URI="/s/en.m3u8"
            #EXT-X-STREAM-INF:BANDWIDTH=5000000,AVERAGE-BANDWIDTH=4000000,RESOLUTION=1920x1080,FRAME-RATE=59.940,CODECS="avc1.64002a,mp4a.40.2",AUDIO="a",VIDEO-RANGE=SDR
            hd.m3u8
            #EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360,CODECS="avc1.4d401e,mp4a.40.2",AUDIO="a"
            ../sd.m3u8
            """.trimIndent(), at,
        ) as HlsList.Master
        assertEquals(listOf(360, 1080), m.variants.map { it.height })
        assertEquals("https://cdn.example/a/sd.m3u8", m.variants[0].url)
        assertEquals("https://cdn.example/a/b/hd.m3u8", m.variants[1].url)
        assertEquals(4_000_000L, m.variants[1].rate)
        assertEquals("https://cdn.example/a/b/en/a.m3u8", m.variants[1].sound?.url)
        assertEquals(listOf("en", "de"), m.sounds.map { it.language })
        assertEquals("English, plain", m.subtitles.single().name)
        assertEquals("https://cdn.example/s/en.m3u8", m.subtitles.single().url)
    }

    /** Upright pictures are called by their shorter side, and a quality chosen is found again by it. */
    @Test
    fun an_upright_quality() {
        val m = Hls.read("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=608x1080\na.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1080x1920\nb.m3u8\n", at) as HlsList.Master
        assertEquals(listOf(608, 1080), m.variants.map { it.lines })
        assertEquals(720, Variant("x", height = 720).lines)
    }

    @Test
    fun pieces_with_keys_and_a_break() {
        val l = media(
            """
            #EXTM3U
            #EXT-X-TARGETDURATION:10
            #EXT-X-MEDIA-SEQUENCE:7
            #EXT-X-KEY:METHOD=AES-128,URI="k1.bin"
            #EXTINF:9.5,
            a.ts
            #EXT-X-KEY:METHOD=AES-128,URI="k2.bin",IV=0xABCDEF
            #EXTINF:10,
            b.ts
            #EXT-X-DISCONTINUITY
            #EXT-X-KEY:METHOD=NONE
            #EXTINF:4
            https://other.example/c.ts
            #EXT-X-ENDLIST
            """,
        )
        assertFalse(l.live)
        assertEquals(listOf(7L, 8L, 9L), l.pieces.map { it.n })
        assertEquals(listOf(9_500L, 10_000L, 4_000L), l.pieces.map { it.ms })
        // Without a first block named, it is the piece's own number.
        assertEquals("00000000000000000000000000000007", l.pieces[0].iv)
        assertEquals("00000000000000000000000000abcdef", l.pieces[1].iv)
        assertEquals("https://cdn.example/a/b/k2.bin", l.pieces[1].key)
        assertNull(l.pieces[2].key)
        assertEquals(listOf(0, 0, 1), l.pieces.map { it.group })
        assertEquals("https://other.example/c.ts", l.pieces[2].url)
    }

    @Test
    fun parts_of_one_file_with_a_header() {
        val l = media(
            """
            #EXTM3U
            #EXT-X-MAP:URI="v.mp4",BYTERANGE="700@0"
            #EXTINF:4,
            #EXT-X-BYTERANGE:1000@700
            v.mp4
            #EXTINF:4,
            #EXT-X-BYTERANGE:500
            v.mp4
            #EXT-X-ENDLIST
            """,
        )
        assertEquals(0L to 699L, l.starts.single().let { it.from to it.to })
        assertEquals(listOf(700L to 1_699L, 1_700L to 2_199L), l.pieces.map { it.from to it.to })
        assertEquals(listOf(0, 0), l.pieces.map { it.start })
    }

    @Test
    fun protected_streams_are_named() {
        fun key(k: String) = Hls.read("#EXTM3U\n#EXT-X-KEY:$k\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST", at)
        assertEquals(HlsList.Protected, key("METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\""))
        assertEquals(HlsList.Protected, key("METHOD=SAMPLE-AES-CTR,URI=\"data:x\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\""))
        assertEquals(HlsList.Protected, key("METHOD=AES-128,URI=\"x\",KEYFORMAT=\"com.microsoft.playready\""))
        assertTrue(key("METHOD=AES-128,URI=\"x\"") is HlsList.Media)
        assertNull(Hls.read("<html>not a list</html>", at))
    }

    private fun mpd(inside: String, length: String = "PT20S") =
        """<?xml version="1.0"?><MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="$length"><Period>$inside</Period></MPD>"""

    @Test
    fun dash_by_number() {
        val d = Dash.read(
            mpd(
                """<AdaptationSet mimeType="video/mp4"><SegmentTemplate timescale="1000" duration="4000" startNumber="5" initialization="${'$'}RepresentationID${'$'}/i.mp4" media="${'$'}RepresentationID${'$'}/${'$'}Number%03d${'$'}.m4s"/>
                <Representation id="hd" bandwidth="3000000" width="1280" height="720" codecs="avc1.4d401f" frameRate="30000/1001"/><Representation id="sd" bandwidth="800000" width="640" height="360" codecs="avc1.4d401e"/></AdaptationSet>
                <AdaptationSet mimeType="audio/mp4" lang="en"><BaseURL>snd/</BaseURL><Representation id="a" bandwidth="128000" codecs="mp4a.40.2"><BaseURL>a.m4a</BaseURL></Representation></AdaptationSet>""",
            ),
            "https://cdn.example/x/m.mpd",
        ) as DashList.Streams
        assertEquals(20_000L, d.ms)
        assertEquals(listOf(360, 720), d.pictures.map { it.height })
        val hd = d.pictures[1]
        assertEquals(29.97, hd.fps, 0.01)
        assertEquals(5, hd.list.pieces.size)
        assertEquals("https://cdn.example/x/hd/i.mp4", hd.list.starts.single().url)
        assertEquals("https://cdn.example/x/hd/005.m4s", hd.list.pieces.first().url)
        assertEquals("https://cdn.example/x/hd/009.m4s", hd.list.pieces.last().url)
        assertEquals("https://cdn.example/x/snd/a.m4a", d.sounds.single().file)
        assertEquals("en", d.sounds.single().language)
    }

    @Test
    fun dash_by_time() {
        val d = Dash.read(
            mpd(
                """<AdaptationSet mimeType="video/webm"><Representation id="v" bandwidth="1" height="720" width="1280" codecs="vp9"><SegmentTemplate timescale="10" initialization="i" media="t${'$'}Time${'$'}">
                <SegmentTimeline><S t="0" d="40" r="1"/><S d="30" r="-1"/></SegmentTimeline></SegmentTemplate></Representation></AdaptationSet>""",
            ),
            "https://cdn.example/m.mpd",
        ) as DashList.Streams
        assertEquals(listOf("t0", "t40", "t80", "t110", "t140", "t170"), d.pictures[0].list.pieces.map { it.url.substringAfterLast('/') })
        assertEquals(20_000L, d.pictures[0].list.ms)
    }

    @Test
    fun dash_protected_or_dangerous() {
        val p = """<AdaptationSet mimeType="video/mp4"><ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/><Representation id="v" bandwidth="1" height="720"><BaseURL>v.mp4</BaseURL></Representation></AdaptationSet>"""
        assertEquals(DashList.Protected, Dash.read(mpd(p), "https://cdn.example/m.mpd"))
        // A document type could name files of the phone: such a list isn't read.
        assertNull(Dash.read("<!DOCTYPE MPD [<!ENTITY x SYSTEM \"file:///etc/hosts\">]>" + mpd("&x;").substringAfter("?>"), "https://cdn.example/m.mpd"))
        assertNull(Dash.read("<MPD", "https://cdn.example/m.mpd"))
    }

    @Test
    fun only_the_pieces_of_a_part() {
        val list = PieceList(List(10) { Piece("https://a.example/$it", ms = 4_000, n = it.toLong()) })
        val c = Planner.crop(list, 13_000, 21_000)
        // 12 to 16 s holds the beginning; one more before it for the picture's last whole frame.
        assertEquals(listOf(2L, 3L, 4L, 5L), c.pieces.map { it.n })
        assertEquals(8_000L, c.at)
        assertEquals(10, Planner.crop(list, 0, 0).pieces.size)
        assertTrue(Planner.crop(list, 50_000, 0).pieces.isEmpty())
    }

    private fun live(first: Long, n: Int, group: Int = 0) =
        PieceList(List(n) { Piece("https://a.example/${first + it}", ms = 2_000, n = first + it, group = group) }, live = true, target = 2_000)

    @Test
    fun a_broadcast_that_only_grows() {
        val a = Growing.with(null, live(100, 6), false)
        assertEquals(listOf(103L, 104L, 105L), a.pieces.map { it.n })
        val next = live(102, 6)
        assertFalse(Growing.gap(a, next))
        val b = Growing.with(a, next, false)
        assertEquals((103L..107L).toList(), b.pieces.map { it.n })
        assertEquals(setOf(0), b.pieces.map { it.group }.toSet())
        // The network was away for longer than the list goes back: a new stretch.
        val far = live(120, 3)
        assertTrue(Growing.gap(b, far))
        val c = Growing.with(b, far, true)
        assertEquals(1, c.pieces.last().group)
        assertEquals(8, c.pieces.size)
        // Numbers that begin again are a new broadcast, not old pieces.
        val again = live(0, 2)
        assertTrue(Growing.gap(c, again))
        assertEquals(10, Growing.with(c, again, true).pieces.size)
    }
}
