package ke.co.kavangi.dannex.ui.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Which copied links the Phone tab offers to download. */
class ClipOfferTest {
    @Test
    fun files_magnets_and_video_pages_are_offered() {
        assertTrue(worthOffering("https://webtorrent.io/torrents/sintel.torrent"))
        assertTrue(worthOffering("https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4"))
        assertTrue(worthOffering("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel"))
        assertTrue(worthOffering("https://www.youtube.com/watch?v=aqz-KE-bpKQ"))
    }

    @Test
    fun articles_and_searches_are_not() {
        assertFalse(worthOffering("https://news.example/article/some-story-n394897"))
        assertFalse(worthOffering("https://example.com/index.html"))
        assertFalse(worthOffering("https://example.com/search.php?q=x"))
        assertFalse(worthOffering("not a link"))
    }
}
