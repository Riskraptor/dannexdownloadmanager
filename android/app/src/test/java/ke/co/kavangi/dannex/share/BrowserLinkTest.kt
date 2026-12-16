package ke.co.kavangi.dannex.share

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the extension in Firefox on this phone hands over (`dannex://add?url=…&title=…`), and what is refused. */
class BrowserLinkTest {

    private fun link(url: String, title: String? = null) =
        "dannex://add?url=" + java.net.URLEncoder.encode(url, "UTF-8") +
            (title?.let { "&title=" + java.net.URLEncoder.encode(it, "UTF-8") } ?: "")

    @Test
    fun a_file_s_address_and_its_name_are_taken_and_always_asked() {
        val p = BrowserLink.parse(link("https://files.example.com/a%20b/report.pdf?x=1&y=2", "  Report  2026 "))!!
        assertEquals("its own query kept whole", "https://files.example.com/a%20b/report.pdf?x=1&y=2", p.url)
        assertEquals("Report 2026", p.title)
        assertTrue("a web page may open such a link too: never the one-tap choice", p.fromBrowser)
    }

    @Test
    fun a_magnet_is_taken() {
        val magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Lab"
        assertEquals(magnet, BrowserLink.parse(link(magnet))!!.url)
    }

    @Test
    fun anything_else_is_refused() {
        assertNull("another app's address", BrowserLink.parse(link("intent://x#Intent;end")))
        assertNull("a file on the phone", BrowserLink.parse(link("file:///sdcard/Download/x.apk")))
        assertNull("a script", BrowserLink.parse(link("javascript:alert(1)")))
        assertNull("no address", BrowserLink.parse("dannex://add?title=x"))
        assertNull("another of DDM's links", BrowserLink.parse("dannex://pair?url=https%3A%2F%2Fa.example"))
        assertNull("not DDM's", BrowserLink.parse(link("https://a.example/x.zip").replace("dannex:", "other:")))
        assertNull("broken", BrowserLink.parse("dannex://add?url=%E0%A4%A"))
        assertNull(BrowserLink.parse(null))
    }

    @Test
    fun a_long_name_is_cut() {
        assertEquals(300, BrowserLink.parse(link("https://a.example/x.zip", "n".repeat(5000)))!!.title!!.length)
    }
}
