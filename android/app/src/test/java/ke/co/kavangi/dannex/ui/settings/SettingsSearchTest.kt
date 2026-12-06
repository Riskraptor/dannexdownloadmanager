package ke.co.kavangi.dannex.ui.settings

import ke.co.kavangi.dannex.ui.oneui.swipeSide
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar

/** Settings' search as typed (case, accents, hyphens aside), the week's order, a swipe's side. */
class SettingsSearchTest {
    @Test
    fun case_accents_and_joiners_dont_matter() {
        assertEquals("wifi only", SettingsSearch.fold("Wi-Fi only"))
        assertEquals("telechargements", SettingsSearch.fold("Téléchargements"))
        assertEquals("ubertragung", SettingsSearch.fold("Übertragung"))
        assertEquals("dont", SettingsSearch.fold("Don’t"))
        assertTrue(SettingsSearch.matches("wifi", listOf("Wi-Fi only")))
        assertTrue(SettingsSearch.matches("WI-FI", listOf("Wi-Fi only")))
        assertTrue(SettingsSearch.matches("telechargement", listOf("Téléchargements")))
    }

    @Test
    fun every_word_must_be_found_somewhere() {
        val texts = listOf("Keep sharing when complete", "When a torrent is complete", "Torrents")
        assertTrue(SettingsSearch.matches("sharing torrent", texts))
        assertTrue(SettingsSearch.matches("  complete   keep ", texts))
        assertFalse(SettingsSearch.matches("sharing video", texts))
        // Nothing typed finds nothing (the groups show instead).
        assertFalse(SettingsSearch.matches("", texts))
        assertFalse(SettingsSearch.matches("   ", texts))
    }

    @Test
    fun a_title_that_starts_with_it_comes_first() {
        assertEquals(0, SettingsSearch.rank("wifi", "Wi-Fi only"))
        assertEquals(1, SettingsSearch.rank("limit", "Speed limit"))
        assertEquals(2, SettingsSearch.rank("imi", "Speed limit"))
        assertEquals(3, SettingsSearch.rank("battery", "Wi-Fi only"))
    }

    @Test
    fun the_week_starts_where_the_phone_says() {
        // ISO days: Monday 0 … Sunday 6.
        assertEquals(listOf(0, 1, 2, 3, 4, 5, 6), weekOrder(Calendar.MONDAY))
        assertEquals(listOf(6, 0, 1, 2, 3, 4, 5), weekOrder(Calendar.SUNDAY))
        assertEquals(listOf(5, 6, 0, 1, 2, 3, 4), weekOrder(Calendar.SATURDAY))
    }

    @Test
    fun a_swipe_to_the_right_is_toward_the_end_only_left_to_right() {
        assertEquals("end", swipeSide(40f, rtl = false, toEnd = "end", toStart = "start"))
        assertEquals("start", swipeSide(-40f, rtl = false, toEnd = "end", toStart = "start"))
        // Arabic: the end is on the left.
        assertEquals("start", swipeSide(40f, rtl = true, toEnd = "end", toStart = "start"))
        assertEquals("end", swipeSide(-40f, rtl = true, toEnd = "end", toStart = "start"))
        assertNull(swipeSide(0f, rtl = false, toEnd = "end", toStart = "start"))
        // A side with nothing to do doesn't move.
        assertNull(swipeSide(40f, rtl = false, toEnd = null, toStart = "start"))
    }
}
