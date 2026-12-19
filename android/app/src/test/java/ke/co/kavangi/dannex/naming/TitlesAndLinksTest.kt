package ke.co.kavangi.dannex.naming

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** `nice_title` and `pick_link`'s desktop tests, ported, and the video pages' rules. */
class TitlesAndLinksTest {
    private val boomplay = "https://www.boomplay.com/search/default/SAMBA%20LAZARO"

    @Test
    fun a_pages_words_and_its_sites_name_come_off() {
        assertEquals("SAMBA LAZARO", Titles.niceTitle("Search: SAMBA LAZARO | Boomplay Music", boomplay))
        assertEquals(
            "Samba Lazaro - Jiwe Limebingirishwa",
            Titles.niceTitle("Samba Lazaro - Jiwe Limebingirishwa MP3 Download & Lyrics", boomplay),
        )
        assertEquals("Samba Lazaro", Titles.niceTitle("Samba Lazaro Songs MP3 Download, New Songs & Albums | Boomplay", boomplay))
        val yt = "https://www.youtube.com/watch?v=x"
        assertEquals(
            "Diamond Platnumz - Jeje (Official Video)",
            Titles.niceTitle("Diamond Platnumz - Jeje (Official Video) - YouTube", yt),
        )
        assertEquals(
            "Jeje by Diamond",
            Titles.niceTitle("Stream Jeje by Diamond | Listen online for free on SoundCloud", "https://soundcloud.com/a/b"),
        )
        assertEquals("News at Ten", Titles.niceTitle("News at Ten - BBC News", "https://www.bbc.co.uk/news/x"))
        assertEquals("Song", Titles.niceTitle("Song | Audiomack", null))
    }

    @Test
    fun a_title_is_kept_where_it_is_the_song() {
        assertEquals("Samba Lazaro - Jiwe", Titles.niceTitle("Samba Lazaro - Jiwe", boomplay))
        assertEquals("YouTube", Titles.niceTitle("YouTube", "https://youtube.com/"))
        assertEquals("Watch Me", Titles.niceTitle("Watch Me", boomplay))
        assertEquals("Download Festival 2026 Live", Titles.niceTitle("Download Festival 2026 Live", null))
        assertEquals("Ngoma ya Kale", Titles.niceTitle("Ngoma ya Kale", null))
    }

    @Test
    fun refused_characters_become_readable() {
        assertEquals("Artist - Song", Titles.niceTitle("Artist: Song", null))
        assertEquals("AC-DC - Thunderstruck", Titles.niceTitle("AC/DC - Thunderstruck", null))
        assertEquals("What Why now", Titles.niceTitle("What? Why* <now>", null))
        assertEquals("He said 'hi'", Titles.niceTitle("He said \"hi\"", null))
        assertEquals("Live at 12-30", Titles.niceTitle("Live at 12:30", null))
        assertEquals("download", Titles.niceTitle("  ", null))
    }

    @Test
    fun the_address_field_first() {
        assertEquals("https://youtu.be/abc", Links.pick("A video", "watch this", "https://youtu.be/abc"))
        assertEquals("https://x.test/a.zip", Links.pick("", "https://x.test/a.zip", "content://media/1"))
    }

    @Test
    fun links_inside_messages() {
        assertEquals("https://youtu.be/dQw4w9WgXcQ?si=Ab_c", Links.pick("", "https://youtu.be/dQw4w9WgXcQ?si=Ab_c", ""))
        assertEquals("https://x.test/file.pdf", Links.pick("", "Look at this: https://x.test/file.pdf. Nice?", ""))
        assertEquals("https://x.test/a", Links.pick("", "(see https://x.test/a)", ""))
        assertEquals("https://en.wikipedia.org/wiki/Rust_(language)", Links.pick("", "https://en.wikipedia.org/wiki/Rust_(language)", ""))
        assertEquals("https://soundcloud.com/a/b", Links.pick("Song – https://soundcloud.com/a/b", "hello", ""))
        assertEquals("magnet:?xt=urn:btih:abc&dn=x", Links.pick("", "magnet:?xt=urn:btih:abc&dn=x", ""))
        assertEquals("https://www.x.test/page", Links.pick("", "go to www.x.test/page now", ""))
        assertEquals("https://x.test/q", Links.pick("", "“https://x.test/q”", ""))
        assertEquals("https://x.test/a?b=1&c=2", Links.pick("", "<https://x.test/a?b=1&c=2>", ""))
        // TikTok's share: words, then its short link.
        assertEquals(
            "https://vm.tiktok.com/ZMabc123/",
            Links.pick(null, "Check out this video on TikTok! https://vm.tiktok.com/ZMabc123/", null),
        )
    }

    @Test
    fun nothing_to_download() {
        assertNull(Links.pick("", "", ""))
        assertNull(Links.pick("Hello", "just words", ""))
        assertNull(Links.pick("", "file:///etc/passwd javascript:alert(1)", ""))
        assertNull(Links.pick("", "https:// nothing", ""))
        assertNull(Links.pick("", "xhttps://x.test/a", ""))
        assertNull(Links.pick("", "https://x.test/" + "a".repeat(9000), ""))
    }

    @Test
    fun magnet_links_name_and_hash() {
        val m = "magnet:?xt=urn:btih:08ADA5A7A6183AAE1E09D831DF6748D566095A10&dn=Sintel+2010&tr=udp%3A%2F%2Ft"
        assertEquals("Sintel 2010", Links.magnetName(m))
        assertEquals("08ada5a7a6183aae1e09d831df6748d566095a10", Links.magnetHash(m))
        assertTrue(Links.isMagnet(m))
        assertFalse(Links.isHttp(m))
    }

    @Test
    fun video_pages_are_told_from_files() {
        assertTrue(VideoPages.isVideoPage("https://www.youtube.com/watch?v=abc"))
        assertTrue(VideoPages.isVideoPage("https://youtu.be/abc"))
        assertTrue(VideoPages.isVideoPage("https://www.tiktok.com/@someone/video/7312345678901234567"))
        assertTrue(VideoPages.isVideoPage("https://vm.tiktok.com/ZMabc123/"))
        assertTrue(VideoPages.isVideoPage("https://www.instagram.com/reel/Cabc/"))
        assertTrue(VideoPages.isShortLink("https://vt.tiktok.com/ZSabc/"))
        assertFalse(VideoPages.isVideoPage("https://x.test/movie.mp4"))
        assertFalse(VideoPages.isVideoPage("https://www.youtube.com/"))
        assertFalse(VideoPages.isShortLink("https://www.tiktok.com/@someone/video/1"))
    }

    /** The same posts as the desktop's `posts_are_recognised` (crates/tools/src/pages.rs). */
    @Test
    fun posts_are_told_from_other_pages() {
        for (yes in listOf(
            "https://www.facebook.com/share/p/1AbCdEfGhI/",
            "https://m.facebook.com/share/1AbCdEfGhI/",
            "https://www.facebook.com/NASA/posts/pfbid02abc",
            "https://www.facebook.com/photo/?fbid=123&set=a.456",
            "https://www.facebook.com/permalink.php?story_fbid=1&id=2",
            "https://www.facebook.com/media/set/?set=a.123",
            "https://www.instagram.com/p/DAbc123xyz/?igsh=abc",
            "https://www.instagram.com/nasa/p/DAbc123xyz/",
            "https://x.com/NASA/status/1800000000000000000?s=46",
            "https://www.tiktok.com/@nasa/photo/7300000000000000000",
            "https://www.reddit.com/r/space/comments/abc123/a_title/",
            "https://www.reddit.com/r/space/s/AbCdEf",
            "https://www.reddit.com/gallery/abc123",
            "https://uk.pinterest.com/pin/123456789/",
            "https://www.threads.net/@nasa/post/C1abc",
            "https://www.tumblr.com/nasa/123456789/a-slug",
            "https://nasa.tumblr.com/post/123456789/a-slug",
            "https://bsky.app/profile/nasa.gov/post/3kabc",
            "https://www.youtube.com/post/UgkxAbC",
        )) assertTrue(yes, VideoPages.isPostPage(yes))
        for (no in listOf(
            "https://www.facebook.com/NASA",
            "https://www.facebook.com/watch/",
            "https://www.instagram.com/nasa/",
            "https://x.com/NASA/status/notanumber",
            "https://www.tiktok.com/@nasa",
            "https://www.reddit.com/r/space/",
            "https://www.pinterest.com/nasa/space-board/",
            "https://bsky.app/profile/nasa.gov",
            "https://www.youtube.com/watch?v=abc",
            "https://example.com/p/abc",
        )) assertFalse(no, VideoPages.isPostPage(no))
    }

    @Test
    fun every_link_in_a_text_once_in_its_order() {
        val text = """
            Two films (https://example.org/a.mp4) and https://example.org/b.mp4, then again https://example.org/a.mp4.
            www.example.net/c.zip
            https://example.org/go?to=https://example.com/inner.zip
            magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel
            no link: xhttps://example.org/d
        """.trimIndent()
        assertEquals(
            listOf(
                "https://example.org/a.mp4", "https://example.org/b.mp4", "https://www.example.net/c.zip",
                "https://example.org/go?to=https://example.com/inner.zip",
                "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel",
            ),
            Links.all(text),
        )
        assertEquals(emptyList<String>(), Links.all("nothing here"))
    }
}
