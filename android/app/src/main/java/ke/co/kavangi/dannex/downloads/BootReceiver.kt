package ke.co.kavangi.dannex.downloads

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import ke.co.kavangi.dannex.core.LastStop
import ke.co.kavangi.dannex.core.Schedule
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.graph
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The phone's own events that transfers may have waited for: it restarted, a memory card was put
 * in, the schedule's hour came (an alarm, which Android lets through while the phone sleeps). The
 * app starts for them, if it wasn't running, and its queue looks again.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action !in HEARD) return
        // Android 12 to 14 let the transfers' service start from here; 15 and later no longer do.
        if (intent.action in STARTS && Build.VERSION.SDK_INT <= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) TransfersWorker.letInForAMoment()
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
        val HEARD = STARTS + Intent.ACTION_MEDIA_MOUNTED + Schedule.ACTION_HOUR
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
