package ke.co.kavangi.dannex.core

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import androidx.core.app.AlarmManagerCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import ke.co.kavangi.dannex.DdmApp
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.BootReceiver
import java.util.Calendar
import java.util.concurrent.TimeUnit

/**
 * The hours the phone's downloads may run (Settings → Downloads → Schedule), and the hours their
 * lower speed limit holds: from a start until an end, minutes of the day, overnight when the end
 * comes first (01:00–07:00, or 23:00–06:00), on the days chosen. An overnight window belongs to
 * the day it starts on (Friday 23:00–06:00 runs into Saturday morning).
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

    /** Whether downloads may run at [now] under [s] (no schedule: always). */
    fun allows(s: Settings, now: Calendar): Boolean =
        !s.scheduleOn || inWindow(minuteOf(now), isoOf(now), s.scheduleStart, s.scheduleEnd, s.scheduleDays)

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

    /**
     * Milliseconds from [now] until the window [start]–[end] on [days] next opens (0: open now);
     * a week at most, null when no day is chosen.
     */
    fun millisUntilOpen(now: Calendar, start: Int, end: Int, days: Int): Long? {
        if (days and Days.ALL == 0) return null
        if (inWindow(minuteOf(now), isoOf(now), start, end, days)) return 0
        val at = (now.clone() as Calendar).apply {
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        for (d in 0..7) {
            val day = (at.clone() as Calendar).apply {
                add(Calendar.DAY_OF_MONTH, d)
                set(Calendar.HOUR_OF_DAY, start / 60)
                set(Calendar.MINUTE, start % 60)
            }
            if (day.after(now) && Days.has(days, isoOf(day))) return day.timeInMillis - now.timeInMillis
        }
        return null
    }

    /** The schedule's alarm, heard by [BootReceiver]. */
    const val ACTION_HOUR = "ke.co.kavangi.dannex.SCHEDULE_HOUR"

    /**
     * Wake the downloads in [millis] even when the app was closed: by an alarm, which comes while
     * the phone sleeps too (work waits for the sleeping phone's next look round, hours later on
     * a still one), and by work, should a battery saver hold the alarm back.
     */
    fun wakeIn(context: Context, millis: Long) {
        val at = SystemClock.elapsedRealtime() + millis.coerceAtLeast(0)
        runCatching {
            val hour = PendingIntent.getBroadcast(
                context, 0, Intent(context, BootReceiver::class.java).setAction(ACTION_HOUR),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            AlarmManagerCompat.setAndAllowWhileIdle(context.getSystemService(AlarmManager::class.java), AlarmManager.ELAPSED_REALTIME_WAKEUP, at, hour)
        }
        val request = OneTimeWorkRequestBuilder<ScheduleWorker>()
            .setInitialDelay(millis.coerceAtLeast(0), TimeUnit.MILLISECONDS)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork("ddm-schedule", ExistingWorkPolicy.REPLACE, request)
    }

    /** Wake the downloads at [minute] even when the app was closed. */
    fun wakeAt(context: Context, minute: Int) = wakeIn(context, millisUntil(Calendar.getInstance(), minute))

    fun cancel(context: Context) {
        WorkManager.getInstance(context).cancelUniqueWork("ddm-schedule")
    }
}

/** The schedule's hour came: the waiting downloads start (the transfers' service takes over). */
class ScheduleWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        (applicationContext as DdmApp).graph.downloads.poke()
        // The poke is taken up on the downloads' own thread: a moment for it to start them.
        kotlinx.coroutines.delay(2_000)
        return Result.success()
    }
}
