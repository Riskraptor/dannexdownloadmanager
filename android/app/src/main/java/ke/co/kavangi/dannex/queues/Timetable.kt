package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.core.Schedule
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.QueueEntity
import java.util.Calendar

/**
 * When a queue runs by itself: from [start] on each of [days] until [stop] (minutes of the day;
 * the next day's when it doesn't come after the start), or until its list is done when there is
 * no stop. Hours are the phone's wall clock: the moments are worked out anew from the calendar
 * given each time, so a trip to another time zone, a clock put right or summer time moves them
 * with it. Pure, tested without Android.
 */
data class Timetable(val start: Int, val stop: Int?, val days: Int) {

    /** The last moment it started at, [now] or before; null when no day is chosen. */
    fun lastOpening(now: Calendar): Long? = (0..7).firstNotNullOfOrNull { back -> opening(now, -back)?.takeIf { it <= now.timeInMillis } }

    /** The next moment it starts at, after [now]. */
    fun nextOpening(now: Calendar): Long? = (0..7).firstNotNullOfOrNull { on -> opening(now, on)?.takeIf { it > now.timeInMillis } }

    /** When the run that started at [opening] ends by the clock ([zoned]'s zone); null: only once its list is done. */
    fun closing(opening: Long, zoned: Calendar): Long? {
        val end = stop ?: return null
        val from = (zoned.clone() as Calendar).apply { timeInMillis = opening }
        // A window of the same day whose start fell into summer time's missing hour may have ended already.
        return if (end > start) maxOf(moment(from, 0, end).timeInMillis, opening) else moment(from, 1, end).timeInMillis
    }

    /** Whether it runs at [now]; without a stop: until [doneAt], when its list last was done. */
    fun open(now: Calendar, doneAt: Long): Boolean {
        val last = lastOpening(now) ?: return false
        return closing(last, now)?.let { now.timeInMillis < it } ?: (doneAt < last)
    }

    private fun opening(now: Calendar, day: Int): Long? =
        moment(now, day, start).takeIf { Days.has(days, Schedule.isoOf(it)) }?.timeInMillis

    /** [minute] of the day [day] days after [base]'s. */
    private fun moment(base: Calendar, day: Int, minute: Int): Calendar = (base.clone() as Calendar).apply {
        // Noon first: adding days at an hour a clock change skips would land on another one.
        set(Calendar.HOUR_OF_DAY, 12)
        add(Calendar.DAY_OF_MONTH, day)
        set(Calendar.HOUR_OF_DAY, minute / 60)
        set(Calendar.MINUTE, minute % 60)
        set(Calendar.SECOND, 0)
        set(Calendar.MILLISECOND, 0)
    }
}

/** [this] queue's hours; null: it has none and runs whenever it may. */
val QueueEntity.timetable: Timetable?
    get() = if (timed) Timetable(startMinute, if (stops) stopMinute else null, days.takeIf { it and Days.ALL != 0 } ?: Days.ALL) else null
