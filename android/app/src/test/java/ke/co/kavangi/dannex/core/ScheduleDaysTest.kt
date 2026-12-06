package ke.co.kavangi.dannex.core

import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar
import java.util.TimeZone

/** The schedule's and the speed limit's days: weekdays, weekends, a night that runs into the next day. */
class ScheduleDaysTest {
    private fun at(day: Int, hour: Int, minute: Int = 0): Calendar = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
        clear()
        // December 2026: Monday the 7th … Sunday the 13th.
        set(2026, Calendar.DECEMBER, day, hour, minute)
    }

    @Test
    fun calendar_days_are_monday_first() {
        assertEquals(0, Schedule.isoOf(at(7, 12)))
        assertEquals(4, Schedule.isoOf(at(11, 12)))
        assertEquals(6, Schedule.isoOf(at(13, 12)))
    }

    @Test
    fun a_weekday_window_is_closed_at_the_weekend() {
        val s = Settings(scheduleOn = true, scheduleStart = 9 * 60, scheduleEnd = 17 * 60, scheduleDays = Days.WEEKDAYS)
        assertTrue(Schedule.allows(s, at(9, 10)))
        assertFalse(Schedule.allows(s, at(12, 10)))
        assertFalse(Schedule.allows(s, at(9, 18)))
        // No schedule: always.
        assertTrue(Schedule.allows(s.copy(scheduleOn = false), at(12, 10)))
    }

    @Test
    fun a_night_belongs_to_the_day_it_starts_on() {
        // Friday only, 23:00 to 06:00: into Saturday morning, but not Friday's early morning.
        val friday = 1 shl 4
        val s = Settings(scheduleOn = true, scheduleStart = 23 * 60, scheduleEnd = 6 * 60, scheduleDays = friday)
        assertTrue(Schedule.allows(s, at(11, 23, 30)))
        assertTrue(Schedule.allows(s, at(12, 5, 59)))
        assertFalse(Schedule.allows(s, at(11, 3)))
        assertFalse(Schedule.allows(s, at(12, 6)))
        assertFalse(Schedule.allows(s, at(12, 23, 30)))
    }

    @Test
    fun the_lower_limit_holds_only_in_its_hours() {
        val s = Settings(speedLimit = 0, limitScheduleOn = true, limitStart = 8 * 60, limitEnd = 18 * 60, limitDays = Days.WEEKDAYS, limitScheduledKbps = 256)
        assertEquals(256, Schedule.limitAt(s, at(8, 12)))
        assertEquals(0, Schedule.limitAt(s, at(8, 19)))
        assertEquals(0, Schedule.limitAt(s, at(13, 12)))
        assertEquals(1000, Schedule.limitAt(s.copy(speedLimit = 1000), at(13, 12)))
        assertEquals(1000, Schedule.limitAt(s.copy(speedLimit = 1000, limitScheduleOn = false), at(8, 12)))
    }

    @Test
    fun the_wait_until_the_window_opens_skips_days_not_chosen() {
        // Saturday noon, weekdays 09:00–17:00: Monday 09:00, 45 hours on.
        assertEquals(45 * 3600_000L, Schedule.millisUntilOpen(at(12, 12), 9 * 60, 17 * 60, Days.WEEKDAYS))
        assertEquals(0L, Schedule.millisUntilOpen(at(9, 10), 9 * 60, 17 * 60, Days.WEEKDAYS))
        assertNull(Schedule.millisUntilOpen(at(9, 10), 9 * 60, 17 * 60, 0))
    }
}
