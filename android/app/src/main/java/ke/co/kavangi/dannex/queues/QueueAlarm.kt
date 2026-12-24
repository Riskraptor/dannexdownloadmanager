package ke.co.kavangi.dannex.queues

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.AlarmManagerCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import ke.co.kavangi.dannex.downloads.BootReceiver
import ke.co.kavangi.dannex.graph
import kotlinx.coroutines.delay
import java.util.concurrent.TimeUnit
import kotlin.math.abs

/**
 * The queues' next hour, kept even with the app closed and the phone asleep: one alarm for the
 * soonest of them, set again whenever something changes (a queue, the clock, the time zone, a
 * restart). Exact once the person allows "Alarms & reminders" (Android 12 and later ask for it,
 * and it is off at first since Android 14): an exact alarm comes on the minute and is one of the
 * few moments Android lets the transfers' service start behind another app. Without it an
 * ordinary alarm comes some minutes late. A work request for the same moment stands by for phones
 * whose battery saver holds alarms back.
 */
object QueueAlarm {
    /** A queue's hour, heard by [BootReceiver]. */
    const val ACTION_HOUR = "ke.co.kavangi.dannex.SCHEDULE_HOUR"

    private const val WORK = "ddm-schedule"

    /** What was last set. */
    private data class Told(val at: Long?, val exact: Boolean) {
        fun same(o: Told) = exact == o.exact && (if (at == null || o.at == null) at == o.at else abs(at - o.at) < 1_000)
    }

    private var last: Told? = null

    /** Whether Android lets the app set alarms that come on the minute (always before Android 12). */
    fun exactAllowed(context: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.S ||
            runCatching { context.getSystemService(AlarmManager::class.java).canScheduleExactAlarms() }.getOrDefault(false)

    private fun operation(context: Context): PendingIntent = PendingIntent.getBroadcast(
        context, 0, Intent(context, BootReceiver::class.java).setAction(ACTION_HOUR),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** Wake the downloads at [at] (wall clock); null: nothing waits for an hour. */
    @Synchronized
    fun set(context: Context, at: Long?, now: Long = System.currentTimeMillis()) {
        val next = Told(at, exactAllowed(context))
        // The downloads look again after every change of anything: the same moment isn't asked for twice.
        if (last?.same(next) == true && (at == null || at > now)) return
        last = next
        if (at == null) {
            cancel(context)
            return
        }
        runCatching {
            val alarms = context.getSystemService(AlarmManager::class.java)
            if (next.exact) {
                AlarmManagerCompat.setExactAndAllowWhileIdle(alarms, AlarmManager.RTC_WAKEUP, at, operation(context))
            } else {
                AlarmManagerCompat.setAndAllowWhileIdle(alarms, AlarmManager.RTC_WAKEUP, at, operation(context))
            }
        }
        val request = OneTimeWorkRequestBuilder<QueueWorker>()
            .setInitialDelay((at - now).coerceAtLeast(0), TimeUnit.MILLISECONDS)
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(WORK, ExistingWorkPolicy.REPLACE, request)
    }

    private fun cancel(context: Context) {
        runCatching { context.getSystemService(AlarmManager::class.java).cancel(operation(context)) }
        WorkManager.getInstance(context).cancelUniqueWork(WORK)
    }

    /** An hour came, the clock or what Android allows changed: what was set counts for nothing. */
    @Synchronized
    fun forget() {
        last = null
    }
}

/** A queue's hour came and no alarm woke the app: the waiting downloads start (the transfers' service takes over). */
class QueueWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        QueueAlarm.forget()
        applicationContext.graph.downloads.poke()
        // The poke is taken up on the downloads' own thread: a moment for it to start them.
        delay(2_000)
        return Result.success()
    }
}
