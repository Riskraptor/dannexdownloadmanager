package ke.co.kavangi.dannex.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.TimeUnit

/** The rules around a page: which links leave the browser, when its bars step aside, how it names itself, what a request is for. */
class PageRulesTest {
    private val page = "https://example.org/a"
    private fun tapped(url: String) = Leaving.decide(url, page, touched = true)
    private fun alone(url: String) = Leaving.decide(url, page, touched = false)

    // ---- links that leave -------------------------------------------------------------------------

    @Test
    fun pages_stay_in_the_tab() {
        assertEquals(Way.Here, tapped("https://films.example/"))
        assertEquals(Way.Here, alone("http://films.example/"))
        assertEquals(Way.Here, alone("blob:https://example.org/5"))
        assertEquals(Way.Here, alone("about:blank"))
    }

    @Test
    fun no_page_opens_the_phones_own_files_or_a_script() {
        for (u in listOf("file:///sdcard/x", "content://contacts/1", "javascript:alert(1)", "data:text/html,hi", "chrome://settings", "", "no scheme")) {
            assertEquals(u, Way.Nowhere(Way.Why.FORBIDDEN), tapped(u))
        }
        // Nor through an app's link.
        assertEquals(Way.Nowhere(Way.Why.FORBIDDEN), tapped("intent:///sdcard/x#Intent;scheme=file;end"))
        assertEquals(Way.Nowhere(Way.Why.FORBIDDEN), tapped("intent://x#Intent;scheme=content;package=a.b;end"))
    }

    @Test
    fun another_app_is_only_ever_asked_for_by_a_tap() {
        assertEquals(Way.OtherApp("tel:+254700000000", "tel", null, null), tapped("tel:+254700000000"))
        assertEquals(Way.OtherApp("mailto:a@example.org", "mailto", null, null), tapped("mailto:a@example.org"))
        assertEquals(Way.Nowhere(Way.Why.UNTOUCHED), alone("market://details?id=x"))
        assertEquals(Way.Nowhere(Way.Why.UNTOUCHED), alone("magnet:?xt=urn:btih:abc"))
        assertEquals(Way.Magnet("magnet:?xt=urn:btih:abc"), tapped("magnet:?xt=urn:btih:abc"))
    }

    @Test
    fun an_apps_link_with_a_page_for_others_falls_back_to_it() {
        val link = "intent://watch/5#Intent;scheme=tube;package=com.example.tube;S.browser_fallback_url=https%3A%2F%2Ftube.example%2Fwatch%2F5;end"
        assertEquals(Way.Instead("https://tube.example/watch/5"), alone(link))
        assertEquals(Way.OtherApp(link, "tube", "com.example.tube", "https://tube.example/watch/5"), tapped(link))
        // The page it names is this very page: no endless circle.
        val here = "intent://a#Intent;scheme=tube;S.browser_fallback_url=https%3A%2F%2Fexample.org%2Fa;end"
        assertEquals(Way.Nowhere(Way.Why.UNTOUCHED), alone(here))
        // A fallback that is no page is none.
        assertEquals(Way.Nowhere(Way.Why.UNTOUCHED), alone("intent://a#Intent;scheme=tube;S.browser_fallback_url=javascript%3Aalert(1);end"))
    }

    @Test
    fun a_web_page_written_as_an_apps_link_opens_here() {
        assertEquals(Way.Instead("https://maps.example/x"), tapped("intent://maps.example/x#Intent;scheme=https;end"))
        val named = "intent://maps.example/x#Intent;scheme=https;package=com.example.maps;end"
        assertEquals(Way.OtherApp(named, "https", "com.example.maps", "https://maps.example/x"), tapped(named))
    }

    // ---- the bars ---------------------------------------------------------------------------------

    @Test
    fun the_bars_go_as_one_reads_on_and_come_back_at_once() {
        val m = BarsMotion(down = 40, up = 20)
        assertFalse(m.scrolled(30, 30, 1_000, true, 0))
        assertTrue(m.scrolled(15, 45, 1_000, true, 10))
        assertFalse(m.shown)
        assertFalse(m.scrolled(-10, 35, 1_000, true, 20))
        assertTrue(m.scrolled(-12, 23, 1_000, true, 30))
        assertTrue(m.shown)
    }

    @Test
    fun a_small_shake_changes_nothing() {
        val m = BarsMotion(40, 20)
        var at = 500
        repeat(50) { i ->
            val dy = if (i % 2 == 0) 15 else -15
            at += dy
            assertFalse(m.scrolled(dy, at, 2_000, true, i * 16L))
        }
        assertTrue(m.shown)
    }

    @Test
    fun a_page_that_moves_itself_or_changes_its_size_leaves_them_alone() {
        val m = BarsMotion(40, 20)
        assertFalse(m.scrolled(900, 900, 2_000, false, 0))
        m.resized(1_000)
        assertFalse(m.scrolled(300, 1_200, 2_000, true, 1_100))
        assertTrue(m.scrolled(300, 1_500, 2_000, true, 1_000 + BarsMotion.QUIET_MS + 1))
    }

    @Test
    fun at_the_top_they_are_there_and_at_the_end_they_are_out_of_the_way() {
        val m = BarsMotion(40, 20)
        assertTrue(m.scrolled(5, 300, 300, true, 0))
        assertFalse(m.shown)
        // Jumped to the top by its own script.
        assertTrue(m.scrolled(-300, 0, 300, false, 10))
        assertTrue(m.shown)
        assertFalse(m.show())
    }

    // ---- names and files in an address -------------------------------------------------------------

    @Test
    fun the_browser_is_no_page_inside_another_app() {
        val own = "Mozilla/5.0 (Linux; Android 15; Phone Build/X; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/139.0.7258.1 Mobile Safari/537.36"
        assertEquals("Mozilla/5.0 (Linux; Android 15; Phone Build/X) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/139.0.7258.1 Mobile Safari/537.36", Agents.phone(own))
        val desktop = Agents.desktop(own)
        assertTrue(desktop, "Chrome/139.0.7258.1" in desktop && "Mobile" !in desktop && "Android" !in desktop)
    }

    @Test
    fun a_file_written_out_in_an_address() {
        assertEquals("text/plain" to "a b", DataUrl.read("data:,a%20b")?.let { it.first to it.second.utf8() })
        assertEquals("text/csv" to "x;y", DataUrl.read("DATA:text/csv;charset=utf-8;base64,eDt5")?.let { it.first to it.second.utf8() })
        assertNull(DataUrl.read("data:nothing"))
        assertNull(DataUrl.read("https://example.org/,a"))
        assertNull(DataUrl.read("data:x/y;base64,***"))
    }

    // ---- what a request is for --------------------------------------------------------------------

    @Test
    fun what_a_request_is_for() {
        fun kind(url: String, vararg h: Pair<String, String>) = RequestKind.of(url, mapOf(*h), false)
        assertEquals("main_frame", RequestKind.of("https://a.example/x.js", emptyMap(), true))
        assertEquals("script", kind("https://a.example/x", "sec-fetch-dest" to "script"))
        assertEquals("sub_frame", kind("https://a.example/x", "Accept" to "text/html,*/*"))
        assertEquals("image", kind("https://a.example/x.php", "Accept" to "image/avif,*/*"))
        assertEquals("script", kind("https://a.example/lib/x.js?v=3", "Accept" to "*/*"))
        assertEquals("font", kind("https://a.example/x.woff2"))
        assertEquals("xmlhttprequest", kind("https://a.example/api", "Accept" to "application/json"))
        assertEquals("other", kind("https://a.example/api"))
    }

    @Test
    fun days_are_the_phones_own() {
        var at = TimeUnit.HOURS.toMillis(22)
        val f = ShieldFigures({ at }) { TimeUnit.HOURS.toMillis(3) }
        // 22:00 by Greenwich is already tomorrow in Nairobi.
        assertEquals(1, f.today())
        repeat(3) { f.stopped() }
        assertEquals(3, f.take())
        assertEquals(0, f.take())
        at = 0
        assertEquals(0, f.today())
    }
}
