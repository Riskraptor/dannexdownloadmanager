package ke.co.kavangi.dannex.core

import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.Settings
import java.util.Calendar

/**
 * The hours a lower speed limit holds (Settings → Downloads): from a start until an end, minutes
 * of the day, overnight when the end comes first (01:00–07:00, or 23:00–06:00), on the days
 * chosen. An overnight window belongs to the day it starts on (Friday 23:00–06:00 runs into
 * Saturday morning). A queue's hours: `queues/Timetable.kt`.
 */
object Schedule {
    fun inWindow(minute: Int, start: Int, end: Int): Boolean = when {
        start == end -> true
        start < end -> minute in start until end
        else -> minute >= start || minute < end
    }

    /** [inWindow] on [days] (bits, Monday first), [iso] the day of the week now (Monday 0). */
    fun inWindow(minute: Int, iso: Int, start: Int, end: Int, days: Int): Boolean {
        val today = Days.has(days, iso)
        val yesterday = Days.has(days, (iso + 6) % 7)
        return when {
            start == end -> today
            start < end -> today && minute in start until end
            else -> (today && minute >= start) || (yesterday && minute < end)
        }
    }

    fun minuteOf(c: Calendar): Int = c.get(Calendar.HOUR_OF_DAY) * 60 + c.get(Calendar.MINUTE)

    fun isoOf(c: Calendar): Int = Days.iso(c.get(Calendar.DAY_OF_WEEK))

    /** The speed limit at [now] (KB/s, 0: none): the scheduled one in its hours, else the usual one. */
    fun limitAt(s: Settings, now: Calendar): Int =
        if (s.limitScheduleOn && inWindow(minuteOf(now), isoOf(now), s.limitStart, s.limitEnd, s.limitDays)) {
            s.limitScheduledKbps
        } else {
            s.speedLimit
        }

    /** Milliseconds from [now] until the next [minute] of the day (a day later when it is now). */
    fun millisUntil(now: Calendar, minute: Int): Long {
        val next = (now.clone() as Calendar).apply {
            set(Calendar.HOUR_OF_DAY, minute / 60)
            set(Calendar.MINUTE, minute % 60)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
            if (!after(now)) add(Calendar.DAY_OF_MONTH, 1)
        }
        return next.timeInMillis - now.timeInMillis
    }
}
