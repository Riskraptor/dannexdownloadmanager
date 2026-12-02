package ke.co.kavangi.dannex.core

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import ke.co.kavangi.dannex.DdmApp
import java.util.Calendar
import java.util.concurrent.TimeUnit

/**
 * The hours the phone's downloads may run (Settings → Schedule): from [start] until [end],
 * minutes of the day, overnight when [end] comes first (01:00–07:00, or 23:00–06:00).
 */
object Schedule {
    fun inWindow(minute: Int, start: Int, end: Int): Boolean = when {
        start == end -> true
        start < end -> minute in start until end
        else -> minute >= start || minute < end
    }

    fun minuteOf(c: Calendar): Int = c.get(Calendar.HOUR_OF_DAY) * 60 + c.get(Calendar.MINUTE)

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

    /** Wake the downloads at [minute] even when the app was closed. */
    fun wakeAt(context: Context, minute: Int) {
        val request = OneTimeWorkRequestBuilder<ScheduleWorker>()
            .setInitialDelay(millisUntil(Calendar.getInstance(), minute), TimeUnit.MILLISECONDS)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork("ddm-schedule", ExistingWorkPolicy.REPLACE, request)
    }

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
