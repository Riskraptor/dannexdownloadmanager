package ke.co.kavangi.dannex.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar
import java.util.TimeZone

/** The lower speed limit's hours: within a day, overnight, always; the wait until the next start. */
class ScheduleTest {
    @Test
    fun hours_within_a_day() {
        assertTrue(Schedule.inWindow(9 * 60, 8 * 60, 17 * 60))
        assertFalse(Schedule.inWindow(17 * 60, 8 * 60, 17 * 60))
        assertFalse(Schedule.inWindow(7 * 60 + 59, 8 * 60, 17 * 60))
    }

    @Test
    fun hours_overnight() {
        assertTrue(Schedule.inWindow(23 * 60 + 30, 23 * 60, 6 * 60))
        assertTrue(Schedule.inWindow(60, 23 * 60, 6 * 60))
        assertFalse(Schedule.inWindow(12 * 60, 23 * 60, 6 * 60))
        assertFalse(Schedule.inWindow(6 * 60, 23 * 60, 6 * 60))
    }

    @Test
    fun the_same_start_and_end_is_all_day() {
        assertTrue(Schedule.inWindow(0, 60, 60))
        assertTrue(Schedule.inWindow(23 * 60 + 59, 60, 60))
    }

    @Test
    fun the_wait_until_the_next_start() {
        val now = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
            clear()
            set(2026, Calendar.DECEMBER, 2, 22, 30)
        }
        assertEquals(150 * 60_000L, Schedule.millisUntil(now, 60))
        assertEquals(30 * 60_000L, Schedule.millisUntil(now, 23 * 60))
        // Now itself: the next day's.
        assertEquals(24 * 3600_000L, Schedule.millisUntil(now, 22 * 60 + 30))
    }
}
