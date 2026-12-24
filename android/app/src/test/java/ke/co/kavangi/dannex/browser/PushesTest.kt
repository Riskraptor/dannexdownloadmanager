package ke.co.kavangi.dannex.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Files a page gives: one for each tap, and by itself one at a time. */
class PushesTest {
    private val p = Pushes()

    @Test
    fun a_page_that_gives_files_in_a_loop_is_asked_about_once() {
        p.opened(100)
        assertTrue("what the person opened may be a file", p.take(200, 0, 0))
        assertEquals(0, (1..500).count { p.take(200L + it, 0, 1) })
        // Saved: the next one may ask. Turned down: not until the page is touched again.
        assertTrue(p.take(900, 0, 0))
        p.refused()
        assertFalse(p.take(1_000, 0, 0))
        assertTrue(p.take(1_200, 1_100, 0))
    }

    @Test
    fun each_tap_is_good_for_one_file() {
        assertTrue(p.take(10, 5, 0))
        assertFalse(p.take(11, 5, 1))
        assertTrue(p.take(20, 15, 1))
        assertFalse(p.take(21, 15, 2))
    }

    @Test
    fun a_page_that_may_give_several_still_has_an_end() {
        p.allow()
        assertEquals(20, (0..100).count { p.take(it.toLong(), 0, minOf(it, 20)) })
        p.another()
        assertFalse("the next page has to be allowed itself", p.take(200, 0, 1))
    }
}
