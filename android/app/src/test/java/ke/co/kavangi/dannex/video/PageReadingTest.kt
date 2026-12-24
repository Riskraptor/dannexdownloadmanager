package ke.co.kavangi.dannex.video

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

/** The page reader's answers as the desktop's tests have them, read into what the sheet shows. */
class PageReadingTest {
    private fun file(name: String) = javaClass.getResource("/video/$name.json")!!.readText()
    private fun video(name: String) = (PageReading.read(file(name), "https://site.example/asked") as PageAnswer.One).video
    private fun offer(name: String, language: String? = null, plays: (Codec.Family, Int, Int, Boolean) -> Boolean = { _, _, _, _ -> true }) =
        Offers.of(video(name), Locale.ENGLISH, language, plays)

    @Test
    fun a_video_with_its_picture_and_sound_apart() {
        val v = video("youtube")
        assertEquals("A Talk", v.title)
        assertEquals("YouTube", v.site)
        assertEquals(212.0, v.seconds, 0.01)
        val o = offer("youtube")
        assertEquals(listOf(1080, 720, 480, 360, 240, 144), o.videos.map { it.lines })
        val best = o.videos.first()
        // H.264 with AAC: what every phone plays and an MP4 holds; not the six-channel sound.
        assertEquals("137", best.main.id)
        assertEquals("140", best.sound?.id)
        assertEquals(Container.MP4, best.container)
        assertEquals(67_600_000L + 3_436_000L, best.size)
        assertFalse(best.about)
        assertFalse(best.whole)
        // 360p is there with its sound in one file: nothing to put together.
        val small = o.videos.first { it.lines == 360 }
        assertEquals("18", small.main.id)
        assertNull(small.sound)
        assertTrue(small.whole)
        assertEquals(listOf("m4a", "opus"), o.sounds.map { it.ext })
        assertEquals(listOf("140", "251"), o.sounds.map { it.main.id })
    }

    @Test
    fun a_real_page_up_to_2160p_with_hdr() {
        val o = offer("youtube_real")
        assertEquals(2160, o.videos.first().lines)
        val hd = o.videos.first { it.lines == 1080 && !it.hdr }
        assertEquals("299", hd.main.id)
        assertEquals(60, hd.fps)
        assertEquals("140", hd.sound?.id)
        // Above 1080p there is no H.264: VP9 with Opus, as a WebM.
        val uhd = o.videos.first { it.lines == 2160 && !it.hdr }
        assertEquals("315", uhd.main.id)
        assertEquals("251", uhd.sound?.id)
        assertEquals(Container.WEBM, uhd.container)
        assertTrue(o.videos.any { it.hdr })
        // No storyboards, and every row can be saved.
        assertTrue(o.videos.all { it.trouble == null && it.lines >= 144 })
    }

    @Test
    fun hdr_the_phone_cant_show_is_no_choice() {
        val o = offer("youtube_real") { _, _, _, hdr -> !hdr }
        assertTrue(o.videos.none { it.hdr })
        assertEquals(2160, o.videos.first().lines)
    }

    @Test
    fun a_kind_the_phone_shows_is_taken_before_one_it_doesnt() {
        val o = offer("youtube") { family, _, _, _ -> family == Codec.Family.VP9 }
        val best = o.videos.first()
        assertEquals("248", best.main.id)
        assertEquals("251", best.sound?.id)
        assertEquals("webm", best.ext)
    }

    @Test
    fun one_file_pages() {
        val p = offer("progressive")
        assertEquals(listOf(720, 480, 240), p.videos.map { it.lines })
        assertTrue(p.videos.all { it.whole && it.ext == "mp4" })
        assertTrue(p.sounds.isEmpty())
        val s = offer("single")
        assertEquals(1, s.videos.size)
        assertEquals(0, s.videos[0].lines)
        assertTrue(s.videos[0].whole)
    }

    @Test
    fun a_song_has_sounds_only() {
        val o = offer("audio_only")
        assertTrue(o.videos.isEmpty())
        assertEquals(listOf("opus", "mp3"), o.sounds.map { it.ext })
        assertEquals(160, o.sounds[0].rate)
        assertTrue(o.sounds[1].whole)
    }

    @Test
    fun a_stream_becomes_an_mp4_of_a_guessed_size() {
        val o = offer("hls_only")
        val best = o.videos.first()
        assertEquals(720, best.lines)
        assertEquals(Container.MP4, best.container)
        assertTrue(best.about)
        assertEquals(300 * 3000 * 125L, best.size)
        // Its sound alone is taken out of a stream that has both.
        assertEquals("m4a", o.sounds.single().ext)
    }

    @Test
    fun a_broadcast_is_live() {
        assertTrue(video("live").live)
        assertEquals(720, offer("live").videos.first().lines)
    }

    @Test
    fun a_playlist_with_what_cant_be_had() {
        val a = PageReading.read(
            """{"_type":"playlist","title":"Walks","webpage_url":"https://www.youtube.com/playlist?list=PL1","extractor_key":"YoutubeTab","channel":"Anna","playlist_count":3,"entries":[
              {"_type":"url","ie_key":"Youtube","id":"a","url":"https://www.youtube.com/watch?v=a","title":"One","duration":61,"thumbnails":[{"url":"https://i.example/s.jpg","width":10,"height":10},{"url":"https://i.example/l.jpg","width":100,"height":90}]},
              null,
              {"_type":"url","ie_key":"Youtube","id":"b","url":"https://www.youtube.com/watch?v=b","title":"[Private video]"},
              {"_type":"url","ie_key":"YoutubeTab","id":"c","url":"https://www.youtube.com/@x/shorts","title":"Shorts"}]}""",
            "https://www.youtube.com/playlist?list=PL1",
        ) as PageAnswer.Many
        assertEquals("Walks", a.list.title)
        assertEquals("YouTube", a.list.site)
        assertEquals(3, a.list.total)
        assertEquals(listOf("One", "[Private video]", "Shorts"), a.list.entries.map { it.title })
        assertEquals("https://i.example/l.jpg", a.list.entries[0].picture)
        assertTrue(a.list.entries[1].unavailable)
        assertTrue(a.list.entries[2].list)
    }

    @Test
    fun a_post_of_two_videos() {
        fun one(n: Int) = """{"id":"$n","title":"Clip $n","webpage_url":"https://x.com/a/status/1","formats":[{"format_id":"f","url":"https://v.example/$n.mp4","ext":"mp4","height":720,"width":1280,"protocol":"https"}]}"""
        val several = PageReading.read("""{"_type":"playlist","title":"Post","extractor_key":"Twitter","webpage_url":"https://x.com/a/status/1","entries":[${one(1)},${one(2)}]}""", "https://x.com/a/status/1") as PageAnswer.Several
        assertEquals("X", several.site)
        assertEquals(listOf(1, 2), several.videos.map { it.item })
        // A post with one video is that video.
        val b = PageReading.read("""{"_type":"playlist","title":"Post","entries":[${one(1)}]}""", "https://x.com/a/status/1") as PageAnswer.One
        assertEquals(0, b.video.item)
    }

    @Test
    fun answers_that_make_no_sense() {
        assertNull(PageReading.read("", "https://a.example/"))
        assertNull(PageReading.read("<html>", "https://a.example/"))
        assertNull(PageReading.read("[1,2]", "https://a.example/"))
        val v = (PageReading.read("""{"title":7,"duration":"long","formats":[{"url":"file:///etc/passwd"},{"url":"https://a.example/v","height":"x","filesize":-5,"tbr":1e999},12]}""", "https://a.example/v") as PageAnswer.One).video
        assertEquals(1, v.formats.size)
        assertEquals(0L, v.formats[0].size)
        assertEquals(0.0, v.seconds, 0.0)
    }

    @Test
    fun protected_streams_are_told_and_never_offered() {
        val text = """{"title":"Film","formats":[{"format_id":"1","url":"https://a.example/1.mpd","height":1080,"has_drm":true,"vcodec":"avc1","acodec":"none"}]}"""
        val o = Offers.of((PageReading.read(text, "https://a.example/") as PageAnswer.One).video, Locale.ENGLISH)
        assertTrue(o.protectedMedia)
        assertTrue(o.empty)
    }

    @Test
    fun the_readers_cookies_as_a_browser_sends_them() {
        assertEquals("CloudFront-Policy=abc=; id=x;y", PageReading.cookies("CloudFront-Policy=\"abc=\"; Domain=.a.example; Path=/; Secure; Expires=1790000000; id=\"x;y\"; Domain=.a.example; Path=/"))
        assertNull(PageReading.cookies(""))
    }

    @Test
    fun a_sound_in_another_language() {
        fun f(id: String, lang: String, rank: Int) = """{"format_id":"$id","url":"https://a.example/$id","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.2","tbr":128,"language":"$lang","language_preference":$rank}"""
        val text = """{"title":"T","formats":[${f("de", "de", -1)},${f("en", "en", 10)},{"format_id":"v","url":"https://a.example/v","ext":"mp4","protocol":"https","vcodec":"avc1.64","acodec":"none","height":720,"width":1280}]}"""
        val v = (PageReading.read(text, "https://a.example/") as PageAnswer.One).video
        val own = Offers.of(v, Locale.ENGLISH)
        assertEquals(listOf("en", "de"), own.languages.map { it.code })
        assertTrue(own.languages[0].original)
        assertEquals("en", own.videos[0].sound?.id)
        assertEquals("de", Offers.of(v, Locale.ENGLISH, "de").videos[0].sound?.id)
    }

    @Test
    fun subtitles_worth_showing() {
        fun s(code: String, url: String, name: String) = """"$code":[{"ext":"json3","url":"$url&fmt=json3"},{"ext":"vtt","url":"$url&fmt=vtt","name":"$name"}]"""
        val text = """{"title":"T","language":"fr","formats":[{"url":"https://a.example/v.mp4","height":720}],
          "subtitles":{${s("nl", "https://a.example/s?lang=nl", "Dutch")}},
          "automatic_captions":{${s("fr-orig", "https://a.example/s?lang=fr", "French (Original)")},${s("fr", "https://a.example/s?lang=fr", "French")},${s("zu", "https://a.example/s?lang=fr&tlang=zu", "Zulu")},${s("en", "https://a.example/s?lang=fr&tlang=en", "English")}}}"""
        val o = Offers.of((PageReading.read(text, "https://a.example/") as PageAnswer.One).video, Locale.GERMAN)
        assertEquals(listOf("nl", "auto:fr-orig"), o.subtitles.map { it.key })
    }

    @Test
    fun the_choice_at_a_quality() {
        val o = offer("youtube")
        assertEquals(720, o.at(720)?.lines)
        assertEquals(480, o.at(500)?.lines)
        assertEquals(144, o.at(100)?.lines)
        assertEquals(1080, o.at(0)?.lines)
    }
}
