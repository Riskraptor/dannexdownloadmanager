package ke.co.kavangi.dannex.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is typed in the address field: an address opens, anything else is searched for; and how an address is shown. */
class AddressTest {
    private val engine = SearchEngine.DUCKDUCKGO
    private fun page(typed: String) = (Address.meant(typed, engine) as? Meant.Page)?.url
    private fun words(typed: String) = (Address.meant(typed, engine) as? Meant.Search)?.words

    @Test
    fun addresses_open() {
        assertEquals("https://example.org", page("example.org"))
        assertEquals("https://example.org/a/b?c=d#e", page("  Example.org/a/b?c=d#e "))
        assertEquals("http://example.org/a", page("HTTP://EXAMPLE.org/a"))
        assertEquals("https://example.org:8443/x", page("https://example.org:8443/x"))
        assertEquals("https://xn--mnchen-3ya.example", page("münchen.example"))
        assertEquals("https://example.co.ke?q=1", page("example.co.ke?q=1"))
    }

    @Test
    fun only_an_address_typed_without_its_scheme_is_a_guess() {
        assertTrue((Address.meant("example.org", engine) as Meant.Page).guessed)
        assertFalse((Address.meant("https://example.org", engine) as Meant.Page).guessed)
    }

    @Test
    fun things_at_home_open_without_a_secure_connection() {
        assertEquals("http://192.168.1.1", page("192.168.1.1"))
        assertEquals("http://192.168.1.1:8080/admin", page("192.168.1.1:8080/admin"))
        assertEquals("http://localhost:3000", page("localhost:3000"))
        assertEquals("http://router:80", page("router:80"))
        assertEquals("http://nas/photos", page("nas/photos"))
        assertEquals("http://[fe80::1]/x", page("[fe80::1]/x"))
    }

    @Test
    fun words_are_searched_for() {
        for (w in listOf("weather", "how to boil an egg", "what is 3.5", "3.14", "node.js", "report.pdf", "song.mp3", "me@example.org", "javascript:alert(1)", "file:///etc/hosts", "c++", "1:30")) {
            assertNull("$w opened as a page", page(w))
            assertEquals(w, words(w))
        }
        assertNull(Address.meant("   ", engine))
    }

    @Test
    fun a_name_that_looks_like_a_file_opens_when_it_is_written_as_an_address() {
        assertEquals("https://www.node.js", page("www.node.js"))
        assertEquals("https://example.zip/", page("example.zip/"))
    }

    @Test
    fun a_search_carries_its_words_and_gives_them_back() {
        for (e in SearchEngine.entries) {
            val url = e.search("blue & green 100% ü")
            assertTrue(url.startsWith("https://"))
            assertEquals(e.title, "blue & green 100% ü", SearchEngine.wordsOf(url))
            assertEquals("blue & green 100% ü", Address.shown(url))
            assertEquals("blue & green 100% ü", Address.editable(url))
        }
        assertNull(SearchEngine.wordsOf("https://example.org/?q=no"))
        assertNull(SearchEngine.wordsOf("https://duckduckgo.com/settings/about?q=no"))
        assertEquals(SearchEngine.DUCKDUCKGO, SearchEngine.of("one that went away"))
    }

    @Test
    fun hosts_and_sites() {
        assertEquals("example.org", Address.host("https://www.Example.org:443/a"))
        assertEquals("example.org", Address.host("https://someone:secret@example.org/"))
        assertEquals("[::1]", Address.host("http://[::1]:8080/"))
        assertNull(Address.host("no address"))
        assertEquals("192.168.1.7", Address.site("http://192.168.1.7/"))
        assertEquals("https://example.org", Address.origin("https://Example.org:443/a?b"))
        assertEquals("http://example.org:8080", Address.origin("http://example.org:8080/a"))
        assertNull(Address.origin("blob:https://example.org/1"))
    }

    @Test
    fun the_bar_never_shows_a_name_before_the_host() {
        // Written to look like another site: what counts is after the @.
        assertEquals("evil.example", Address.shown("https://bank.example@evil.example/login"))
    }

    @Test
    fun the_same_page() {
        assertTrue(Address.samePage("https://example.org/a/#top", "https://example.org/a"))
        assertFalse(Address.samePage("https://example.org/a?x=1", "https://example.org/a"))
        assertFalse(Address.samePage(null, null))
    }
}
