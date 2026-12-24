package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.SiteCookies
import okhttp3.OkHttp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** What goes to which site: on Android, where the list of the names people share a site under is. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class SitesTest {
    /** As the app's start does it (BrowserNetTest checks that the manifest asks for it). */
    @Before
    fun list() = OkHttp.initialize(RuntimeEnvironment.getApplication())

    @Test
    fun sites_and_their_hosts() {
        assertTrue(SiteCookies.goWith("https://example.com/p", "https://media.example.com/v"))
        assertTrue(SiteCookies.goWith("https://www.example.com/p", "https://www.example.com/v"))
        // Two people's sites under one name aren't one site, whatever the first is called.
        assertFalse(SiteCookies.goWith("https://m.github.io/p", "https://alice.github.io/v"))
        assertFalse(SiteCookies.goWith("https://www.github.io/p", "https://alice.github.io/v"))
        assertFalse(SiteCookies.goWith("https://bob.pages.dev/p", "https://alice.pages.dev/v"))
        // What was given over a secure connection never goes over an open one.
        assertFalse(SiteCookies.goWith("https://example.com/p", "http://example.com/v"))
        assertTrue(SiteCookies.goWith("http://example.com/p", "https://example.com/v"))
        assertFalse(SiteCookies.goWith("https://example.com/p", "https://example.com.evil.net/v"))
        assertFalse(SiteCookies.goWith("https://example.com/p", "https://notexample.com/v"))
        assertEquals("a.example", Address.host("https://user:x@A.example:8443/p"))
        assertFalse(Address.valid("file:///etc/hosts"))
        assertFalse(Address.valid("https://a.example/\n--exec"))
        assertTrue(Address.valid("https://a.example/?q=ü"))
    }

    @Test
    fun a_streams_pieces_on_another_site_get_no_cookies() {
        val asking = Asking("DDM", mapOf("Authorization" to "Bearer x", "Origin" to "https://a.example", "referer" to "https://a.example/watch?v=1"), "sid=1", null, "https://a.example/list.m3u8")
        fun of(url: String) = asking.request(url).headers
        val own = of("https://media.a.example/1.ts")
        assertEquals(listOf("sid=1", "Bearer x", "https://a.example/"), listOf(own["Cookie"], own["Authorization"], own["Referer"]))
        assertEquals("https://a.example/watch?v=1", of("https://a.example/1.ts")["Referer"])
        val other = of("https://cdn.example/1.ts")
        assertEquals(listOf(null, null, "https://a.example/", "https://a.example"), listOf(other["Cookie"], other["Authorization"], other["Referer"], other["Origin"]))
        // Nor over an open connection.
        assertNull(of("http://a.example/1.ts")["Cookie"])
    }
}
