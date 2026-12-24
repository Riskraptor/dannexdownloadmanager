package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.video.PageMedia.Kind
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a page holds, told from its requests and from its script: each thing once, no pieces, no noise. */
class FindsTest {
    private var now = 0L
    private val finds = PageFinds { now }
    private val player = mapOf("Accept-Encoding" to "identity;q=1, *;q=0", "Range" to "bytes=0-", "X-Thing" to "no")

    private fun names() = finds.list().map { it.name }

    // ---- recognising ------------------------------------------------------------------------------

    @Test
    fun the_badge_counts_what_a_person_comes_for_and_the_title_what_its_list_shows() {
        val l = listOf(
            Find("https://a.example/v.mp4", Kind.VIDEO, "v.mp4"),
            Find("https://a.example/v.en.vtt", Kind.SUBTITLES, "v.en.vtt"),
            Find("https://a.example/p.jpg", Kind.IMAGE, "p.jpg"),
            Find("https://a.example/drm.m3u8", Kind.STREAM, "drm.mp4", locked = true),
        )
        assertEquals(1, l.offered(known = false, pieces = false))
        assertEquals(3, l.listed(Kind.entries.toSet(), band = false))
        assertEquals(1, l.listed(setOf(Kind.SUBTITLES), band = false))
        assertEquals(0, l.listed(setOf(Kind.STREAM), band = false))
        assertEquals(4, l.listed(Kind.entries.toSet(), band = true))
        assertEquals(2, l.offered(known = true, pieces = false))
    }

    @Test
    fun by_name_by_type_and_by_what_the_address_says() {
        assertEquals(Kind.VIDEO, Recognise.kind("https://a.example/films/One.MP4?x=1"))
        assertEquals(Kind.AUDIO, Recognise.kind("https://a.example/x", "audio/mpeg; charset=x"))
        assertEquals(Kind.STREAM, Recognise.kind("https://a.example/x/master.m3u8?t=5"))
        assertEquals(Kind.STREAM, Recognise.kind("https://a.example/x", "application/vnd.apple.mpegurl"))
        assertEquals(Kind.VIDEO, Recognise.kind("https://a.example/get?id=5&mime=video%2Fwebm"))
        assertEquals(Kind.SUBTITLES, Recognise.kind("https://a.example/en.vtt"))
        assertEquals(Kind.FILE, Recognise.kind("https://a.example/app.apk"))
        assertEquals(Kind.IMAGE, Recognise.kind("https://a.example/p.webp"))
        assertNull(Recognise.kind("https://a.example/script.js"))
        assertNull(Recognise.kind("https://a.example/"))
        assertNull(Recognise.kind("blob:https://a.example/5", "video/mp4"))
    }

    @Test
    fun pieces_of_a_stream_are_no_files() {
        for (u in listOf("https://a.example/v/seg-12.ts", "https://a.example/v/chunk_0005.mp4", "https://a.example/v/init.mp4", "https://a.example/v/5.m4s", "https://a.example/play?id=1&range=0-500", "https://a.example/v/chunk-stream0-00001.mp4", "https://a.example/v/part0012.mp4")) {
            assertTrue(u, Recognise.isPiece(u))
        }
        for (u in listOf("https://a.example/v/Segovia.mp4", "https://a.example/film.mp4?range=1", "https://a.example/part-of-your-world.mp3", "https://a.example/The.Film-part2.mp4", "https://a.example/a-chunk-of-gold.mp4")) {
            assertFalse(u, Recognise.isPiece(u))
        }
    }

    @Test
    fun a_file_whose_name_says_nothing_takes_the_pages() {
        assertEquals("One film.mp4", Recognise.name("https://a.example/videoplayback?id=1", Kind.VIDEO, "video/mp4", "One film"))
        assertEquals("One film.mp4", Recognise.name("https://a.example/hls/master.m3u8", Kind.STREAM, null, "One film"))
        assertEquals("Big_River_720p.mp4", Recognise.name("https://a.example/Big_River_720p.mp4", Kind.VIDEO, null, "A page"))
        assertEquals(720, Recognise.qualityIn("Big_River_720p.mp4"))
        assertNull(Recognise.qualityIn("Room 1080x1920 of 17200"))
    }

    // ---- the list ---------------------------------------------------------------------------------

    @Test
    fun each_thing_once_and_what_plays_first() {
        assertTrue(finds.request("https://a.example/manual.pdf", emptyMap(), null))
        assertTrue(finds.request("https://a.example/one.mp4?range=0-1&cb=1", emptyMap(), null))
        assertFalse("the same again", finds.request("https://a.example/one.mp4?range=2-3&cb=2", emptyMap(), null))
        assertTrue(finds.request("https://a.example/two.mp4", player, null))
        assertFalse(finds.request("https://a.example/app.js", emptyMap(), null))
        assertFalse("pictures only when asked for", finds.request("https://a.example/a.jpg", emptyMap(), null))
        assertEquals(listOf("two.mp4", "one.mp4", "manual.pdf"), names())
        assertTrue(finds.list().first().playing)
        assertEquals(3, finds.list().worth())
        assertEquals("the page's own video is one more", 4, finds.list().offered(known = true, pieces = false))
        assertEquals("its pieces are the video that is listed", 3, finds.list().offered(known = false, pieces = true))
        assertEquals("nothing but pieces: the page is asked for it", 1, emptyList<Find>().offered(known = false, pieces = true))
        assertEquals("what can't be saved isn't counted", 0, finds.list().map { it.copy(locked = true) }.worth())
    }

    @Test
    fun only_what_a_later_request_needs_is_kept_of_the_pages_own() {
        finds.request("https://a.example/two.mp4", player + ("Referer" to "https://a.example/p") + ("Cookie" to "s=1"), null)
        assertEquals(mapOf("Referer" to "https://a.example/p"), finds.list().single().headers)
        assertFalse("no address in a log", "a.example" in finds.list().single().toString())
    }

    @Test
    fun a_players_file_without_a_name_is_a_video_still() {
        assertTrue(finds.request("https://a.example/media/9f3a", player, "A film"))
        assertEquals("A film.mp4", finds.list().single().name)
    }

    @Test
    fun a_streams_qualities_are_one_find() {
        assertTrue(finds.request("https://a.example/film/master.m3u8", emptyMap(), "A film"))
        now += 400
        assertFalse(finds.request("https://a.example/film/720/index.m3u8", emptyMap(), "A film"))
        // Another stream of the page, elsewhere or later.
        assertTrue(finds.request("https://a.example/other/master.m3u8", emptyMap(), "Another"))
        now += 60_000
        assertTrue(finds.request("https://a.example/other/second.m3u8", emptyMap(), "Second"))
    }

    @Test
    fun a_streams_own_list_takes_its_parts_out() {
        finds.request("https://a.example/v/a.m3u8", emptyMap(), null)
        finds.request("https://b.example/v/b.m3u8", emptyMap(), null)
        assertEquals(2, finds.list().size)
        val a = finds.list().first()
        assertTrue(finds.learned(a.copy(height = 1080, looked = true), listOf("https://b.example/v/b.m3u8")))
        assertEquals(1080, finds.list().single().height)
        assertFalse("gone meanwhile", finds.learned(a.copy(url = "https://c.example/x.m3u8")))
    }

    @Test
    fun the_script_and_the_requests_tell_of_the_same_thing() {
        finds.request("https://a.example/one.mp4", mapOf("Origin" to "https://a.example"), null)
        assertTrue(finds.element(Seen("https://a.example/one.mp4", playing = true, seconds = 63, height = 480, poster = "https://a.example/p.jpg", title = "One")))
        val f = finds.list().single()
        assertEquals(63, f.seconds)
        assertEquals(480, f.height)
        assertEquals("https://a.example", f.headers["Origin"])
        assertFalse("nothing new", finds.element(Seen("https://a.example/one.mp4")))
        assertFalse(finds.element(Seen("javascript:alert(1)", playing = true)))
        assertFalse(finds.element(Seen("https://a.example/page.html")))
    }

    @Test
    fun protected_streams_say_so() {
        finds.request("https://a.example/film/manifest.mpd", emptyMap(), "A film")
        assertTrue(finds.lock())
        assertFalse(finds.lock())
        assertTrue(finds.list().single().locked)
    }

    @Test
    fun a_page_cannot_fill_the_phone() {
        repeat(1_000) { finds.request("https://a.example/f$it.zip", emptyMap(), null) }
        assertEquals(PageFinds.MAX, finds.list().size)
        assertFalse(finds.request("https://a.example/" + "a".repeat(20_000) + ".zip", emptyMap(), null))
    }

    // ---- one page after another -------------------------------------------------------------------

    @Test
    fun a_new_pages_requests_are_its_own_and_a_download_leaves_the_old_page_as_it_was() {
        val r = PageRecords { now }
        r.asked("https://a.example/1")
        r.started("https://a.example/1")
        r.request("https://a.example/one.mp4", emptyMap(), null)
        r.stopped()
        assertEquals(1, r.now.finds.list().size)
        // The next page's first requests come before it starts.
        r.asked("https://a.example/2")
        r.request("https://a.example/two.mp4", emptyMap(), null)
        r.stopped()
        r.started("https://a.example/2")
        assertEquals(listOf("two.mp4"), r.now.finds.list().map { it.name })
        assertEquals(1, r.now.stopped)
        // A link that turns out to be a file: the page showing stays the page.
        r.asked("https://a.example/file")
        assertEquals("https://a.example/file", r.page)
        r.dropped()
        assertEquals("https://a.example/2", r.page)
        assertEquals(listOf("two.mp4"), r.now.finds.list().map { it.name })
    }

    @Test
    fun a_page_that_goes_on_by_itself_counts_anew() {
        val r = PageRecords { now }
        r.asked("https://a.example/1")
        r.started("https://a.example/1")
        r.stopped()
        assertFalse("only another part of it", r.moved("https://a.example/1#part"))
        assertEquals(1, r.now.stopped)
        assertTrue(r.moved("https://a.example/2"))
        assertEquals(0, r.now.stopped)
    }

    @Test
    fun a_failed_part_is_not_the_page() {
        val r = PageRecords { now }
        r.asked("https://a.example/1")
        r.request("https://cdn.example/x.js", emptyMap(), null)
        assertTrue(r.isPage("https://a.example/1"))
        assertTrue("where the site sent on to", r.isPage("https://www.a.example/1"))
        assertFalse(r.isPage("https://cdn.example/x.js"))
        r.started("https://a.example/1")
        assertFalse(r.isPage("https://other.example/"))
    }

    // ---- what the script says ---------------------------------------------------------------------

    @Test
    fun the_scripts_words_are_a_strangers() {
        val found = PageMessage.read("""{"t":"found","list":[{"u":"https://a.example/a.mp4","p":true,"d":12,"h":99999,"k":"video"},{"p":true},5,{"u":"https://a.example/b","k":"odd"}]}""")
        val seen = (found as PageMessage.Found).seen
        assertEquals(2, seen.size)
        assertEquals(12, seen[0].seconds)
        assertNull("no such height", seen[0].height)
        assertNull(seen[1].kind)
        assertEquals(PageMessage.Locked, PageMessage.read("""{"t":"locked"}"""))
        assertTrue(PageMessage.names("""{"t":"name","u":"blob:https://a.example/1","n":"notes.txt"}"""))
        assertFalse(PageMessage.names("""{"t":"names","u":"https://a.example/","c":"","i":""}"""))
        assertEquals(PageMessage.Piece("k1", "QUJD", false), PageMessage.read("""{"t":"piece","k":"k1","d":"QUJD"}"""))
        assertEquals(PageMessage.Size("k1", 5_000_000_000), PageMessage.read("""{"t":"size","k":"k1","z":5000000000}"""))
        assertNull(PageMessage.read("""{"t":"size","k":"k1","z":-1}"""))
        assertNull(PageMessage.read("""{"t":"size","k":"k1"}"""))
        for (bad in listOf(null, "", "[]", "{}", "5", """{"t":"start"}""", """{"t":"piece","k":"${"x".repeat(65)}"}""", """{"t":"else"}""", "x".repeat(PageMessage.MAX + 1))) {
            assertNull(PageMessage.read(bad))
        }
    }

    @Test
    fun an_address_told_to_a_page_stays_an_address() {
        val url = "blob:https://a.example/x\"}{\"t\":\"hide"
        val o = Json.parseToJsonElement(PageScripts.give(url, "k")).jsonObject
        assertEquals(listOf("give", "k", url), listOf("t", "k", "u").map { o.getValue(it).jsonPrimitive.content })
        assertEquals("""{"t":"next","k":"k"}""", PageScripts.next("k"))
        assertEquals("""{"t":"drop","k":"k"}""", PageScripts.drop("k"))
    }

    // ---- streams' lists ---------------------------------------------------------------------------

    @Test
    fun a_master_list_names_its_qualities() {
        val l = StreamLook.read(
            """
            #EXTM3U
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="English, plain",URI="audio/en.m3u8"
            #EXT-X-STREAM-INF:BANDWIDTH=1280000,CODECS="avc1.4d,mp4a.40",RESOLUTION=1280x720
            720/index.m3u8
            #EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080
            https://cdn.example/1080.m3u8
            """.trimIndent(),
            "https://a.example/film/master.m3u8?t=1",
        )!!
        assertEquals(listOf(1080, 720), l.lines)
        assertEquals(listOf("https://a.example/film/audio/en.m3u8", "https://a.example/film/720/index.m3u8", "https://cdn.example/1080.m3u8"), l.parts)
        assertFalse(l.locked)
        assertFalse(l.live)
        assertNull(l.seconds)
    }

    /** A phone's upright video: 1080 × 1920 is 1080p, by its shorter side. */
    @Test
    fun an_upright_streams_qualities() {
        val hls = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1080x1920\na.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=480x854\nb.m3u8\n"
        assertEquals(listOf(1080, 480), StreamLook.read(hls, "https://a.example/x.m3u8")!!.lines)
        val dash = """<MPD type="static"><Period><AdaptationSet><Representation height="1280" id="1" width="720"/><Representation id="2" width="1080" height="1920"/></AdaptationSet></Period></MPD>"""
        assertEquals(listOf(1080, 720), StreamLook.read(dash, "https://a.example/x.mpd")!!.lines)
    }

    @Test
    fun a_list_of_pieces_tells_its_length_and_whether_it_goes_on() {
        val pieces = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n" + "#EXTINF:9.6,\na.ts\n".repeat(10)
        val done = StreamLook.read("$pieces#EXT-X-ENDLIST", "https://a.example/x.m3u8")!!
        assertEquals(96, done.seconds)
        assertFalse("a key any player fetches is no protection", done.locked)
        val live = StreamLook.read(pieces, "https://a.example/x.m3u8")!!
        assertTrue(live.live)
        assertNull(live.seconds)
        assertTrue(StreamLook.read("#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,KEYFORMAT=\"com.apple.streamingkeydelivery\",URI=\"skd://x\"", "https://a.example/")!!.locked)
    }

    @Test
    fun a_dash_list() {
        val l = StreamLook.read(
            """<?xml version="1.0"?><MPD type="static" mediaPresentationDuration="PT1H2M3.5S"><Period><AdaptationSet><Representation id="1" width="640" height="360"/><Representation id="2" height="1080"/></AdaptationSet></Period></MPD>""",
            "https://a.example/x.mpd",
        )!!
        assertEquals(3_723, l.seconds)
        assertEquals(listOf(1080, 360), l.lines)
        assertTrue(StreamLook.read("<MPD type=\"dynamic\"><ContentProtection/></MPD>", "https://a.example/")!!.let { it.live && it.locked && it.seconds == null })
        assertNull(StreamLook.read("<html>sign in</html>", "https://a.example/"))
        assertNull(StreamLook.isoSeconds("PT"))
        assertNull(StreamLook.isoSeconds("soon"))
    }
}
