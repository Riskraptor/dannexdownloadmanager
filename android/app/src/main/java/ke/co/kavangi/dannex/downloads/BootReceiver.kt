package ke.co.kavangi.dannex.downloads

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import ke.co.kavangi.dannex.core.LastStop
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.queues.QueueAlarm
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The phone's own events that transfers may have waited for: it restarted, a memory card was put
 * in, a queue's hour came (an alarm, which Android lets through while the phone sleeps), the
 * clock or the time zone was changed, exact alarms were allowed. The app starts for them, if it
 * wasn't running, and the downloads look again (and set the next hour's alarm).
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action !in HEARD) return
        // The hour is here, or the one set before may be another moment now.
        if (intent.action != Intent.ACTION_MEDIA_MOUNTED) QueueAlarm.forget()
        if (letsIn(intent.action, Build.VERSION.SDK_INT, QueueAlarm.exactAllowed(context))) TransfersWorker.letInForAMoment()
        val g = context.graph
        g.downloads.poke()
        // The app stays up for the queue to look and to ask for its service.
        val pending = goAsync()
        g.scope.launch {
            try {
                delay(5_000)
            } finally {
                pending.finish()
            }
        }
    }

    internal companion object {
        /** A restart, as Android says it and as some makers' quick restarts do. */
        val STARTS = setOf(Intent.ACTION_BOOT_COMPLETED, "android.intent.action.QUICKBOOT_POWERON")

        /** The clock set, another time zone: the queues' hours are other moments now. */
        private val CLOCK = setOf(Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED)

        /** Exact alarms allowed (AlarmManager.ACTION_SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED, Android 12 and later). */
        const val EXACT_ALLOWED = "android.app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED"
        val HEARD = STARTS + CLOCK + Intent.ACTION_MEDIA_MOUNTED + QueueAlarm.ACTION_HOUR + EXACT_ALLOWED

        /**
         * Whether Android lets the transfers' service start from [action] behind another app
         * (Android 12 and later ask): from an exact alarm and a change of the clock always, from
         * a restart up to Android 14.
         */
        fun letsIn(action: String?, sdk: Int, exact: Boolean): Boolean = when (action) {
            in STARTS -> sdk <= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
            QueueAlarm.ACTION_HOUR -> exact
            else -> action in CLOCK
        }
    }
}

/**
 * Whether the phone restarted since the app last ran, as the app's start finds it: with Settings
 * → Go on after a restart off, what ran before then waits, paused, until the person resumes it.
 * Found by the phone's count of its starts, not by the announcement of one: that comes after the
 * app has started for it (and again, on Android 15, when a stopped app is opened).
 */
class Restarted(context: Context, boot: Long = LastStop.bootOf(context)) {
    private val since: Boolean

    init {
        val prefs = context.getSharedPreferences("restarts", Context.MODE_PRIVATE)
        val last = prefs.getLong("boot", 0)
        since = last != 0L && last != boot
        if (last != boot) prefs.edit().putLong("boot", boot).apply()
    }

    /** Whether what ran before is to wait, under [s]. */
    fun waits(s: Settings): Boolean = since && !s.resumeAfterReboot
}
