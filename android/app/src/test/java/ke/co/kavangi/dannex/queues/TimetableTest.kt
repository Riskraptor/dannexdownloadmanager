package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.data.Days
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar
import java.util.TimeZone

/** A queue's hours: its days, nights that run into the next day, summer time, another time zone. */
class TimetableTest {
    private val utc = TimeZone.getTimeZone("UTC")
    private val berlin = TimeZone.getTimeZone("Europe/Berlin")

    private fun at(month: Int, day: Int, hour: Int, minute: Int = 0, zone: TimeZone = utc, year: Int = 2026): Calendar =
        Calendar.getInstance(zone).apply {
            clear()
            set(year, month, day, hour, minute)
        }

    /** December 2026: Monday the 7th … Sunday the 13th. */
    private fun dec(day: Int, hour: Int, minute: Int = 0) = at(Calendar.DECEMBER, day, hour, minute)

    private val friday = 1 shl 4

    @Test
    fun a_night_belongs_to_the_day_it_starts_on() {
        val t = Timetable(23 * 60, 6 * 60, friday)
        assertTrue(t.open(dec(11, 23, 30), 0))
        assertTrue("into Saturday morning", t.open(dec(12, 5, 59), 0))
        assertFalse("its end is not in it", t.open(dec(12, 6), 0))
        assertFalse("Friday's early morning was Thursday's night", t.open(dec(11, 3), 0))
        assertFalse(t.open(dec(12, 23, 30), 0))
    }

    @Test
    fun the_next_start_skips_days_not_chosen() {
        val t = Timetable(9 * 60, 17 * 60, Days.WEEKDAYS)
        assertEquals(dec(14, 9).timeInMillis, t.nextOpening(dec(12, 12)))
        assertEquals("later the same day", dec(9, 9).timeInMillis, t.nextOpening(dec(9, 8, 59)))
        assertEquals("the start itself is not ahead any more", dec(10, 9).timeInMillis, t.nextOpening(dec(9, 9)))
        // One day a week, just after it: a week on.
        assertEquals(dec(18, 23).timeInMillis, Timetable(23 * 60, 6 * 60, friday).nextOpening(dec(11, 23)))
        assertNull("no day chosen", Timetable(60, 120, 0).nextOpening(dec(9, 9)))
        assertNull(Timetable(60, 120, 0).lastOpening(dec(9, 9)))
    }

    @Test
    fun the_same_start_and_end_is_a_whole_day() {
        val t = Timetable(6 * 60, 6 * 60, friday)
        assertTrue(t.open(dec(11, 6), 0))
        assertTrue(t.open(dec(12, 5, 59), 0))
        assertFalse(t.open(dec(12, 6), 0))
    }

    @Test
    fun without_a_stop_it_runs_until_its_list_is_done() {
        val t = Timetable(60, null, Days.ALL)
        val now = dec(9, 14)
        assertTrue("since one at night", t.open(now, doneAt = 0))
        assertTrue("done yesterday: today's start counts", t.open(now, doneAt = dec(8, 5).timeInMillis))
        assertFalse("done this morning: until tomorrow", t.open(now, doneAt = dec(9, 5).timeInMillis))
        assertNull(t.closing(t.lastOpening(now)!!, now))
    }

    @Test
    fun the_end_is_the_next_days_when_it_comes_first() {
        val night = Timetable(23 * 60, 6 * 60, Days.ALL)
        assertEquals(dec(10, 6).timeInMillis, night.closing(dec(9, 23).timeInMillis, dec(9, 23)))
        val day = Timetable(8 * 60, 17 * 60, Days.ALL)
        assertEquals(dec(9, 17).timeInMillis, day.closing(dec(9, 8).timeInMillis, dec(9, 12)))
    }

    @Test
    fun a_new_year_and_a_month_s_end_are_days_like_others() {
        val night = Timetable(23 * 60, 2 * 60, Days.ALL)
        assertTrue(night.open(at(Calendar.JANUARY, 1, 1, year = 2027), 0))
        assertEquals(at(Calendar.DECEMBER, 31, 23).timeInMillis, night.nextOpening(at(Calendar.DECEMBER, 31, 12)))
        assertEquals(at(Calendar.JANUARY, 1, 23, year = 2027).timeInMillis, night.nextOpening(at(Calendar.DECEMBER, 31, 23)))
    }

    /** Berlin, 29 March 2026: 02:00 is followed by 03:00. */
    @Test
    fun an_hour_that_summer_time_skips_is_kept_at_the_next_one() {
        val t = Timetable(2 * 60 + 30, 5 * 60, Days.ALL)
        val before = at(Calendar.MARCH, 29, 1, zone = berlin)
        val opens = t.nextOpening(before)!!
        val seen = Calendar.getInstance(berlin).apply { timeInMillis = opens }
        assertEquals("the same day", 29, seen.get(Calendar.DAY_OF_MONTH))
        assertEquals(3, seen.get(Calendar.HOUR_OF_DAY))
        assertTrue(t.open(at(Calendar.MARCH, 29, 4, zone = berlin), 0))
        // A window wholly inside the missing hour has nothing to run in, and hangs nothing.
        val gone = Timetable(2 * 60, 2 * 60 + 30, Days.ALL)
        assertFalse(gone.open(at(Calendar.MARCH, 29, 4, zone = berlin), 0))
        assertEquals(30, Calendar.getInstance(berlin).apply { timeInMillis = gone.nextOpening(at(Calendar.MARCH, 29, 12, zone = berlin))!! }.get(Calendar.DAY_OF_MONTH))
    }

    /** Berlin, 25 October 2026: 02:00 to 03:00 comes twice. */
    @Test
    fun a_night_with_one_hour_more_ends_by_the_clock() {
        val t = Timetable(23 * 60, 6 * 60, Days.ALL)
        val start = at(Calendar.OCTOBER, 24, 23, zone = berlin)
        val end = t.closing(start.timeInMillis, start)!!
        assertEquals("eight hours, not seven", 8 * 3600_000L, end - start.timeInMillis)
        assertTrue(t.open(Calendar.getInstance(berlin).apply { timeInMillis = end - 1 }, 0))
        assertFalse(t.open(Calendar.getInstance(berlin).apply { timeInMillis = end }, 0))
    }

    @Test
    fun another_time_zone_moves_the_hours_with_the_phone() {
        val t = Timetable(60, 7 * 60, Days.ALL)
        val moment = at(Calendar.DECEMBER, 9, 5, 30).timeInMillis
        val inBerlin = Calendar.getInstance(berlin).apply { timeInMillis = moment }
        val inTokyo = Calendar.getInstance(TimeZone.getTimeZone("Asia/Tokyo")).apply { timeInMillis = moment }
        assertTrue("half past six in the morning", t.open(inBerlin, 0))
        assertFalse("afternoon there", t.open(inTokyo, 0))
        assertEquals(10.5 * 3600_000, (t.nextOpening(inTokyo)!! - moment).toDouble(), 0.0)
    }
}
