package ke.co.kavangi.dannex.core

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The app was stopped from outside while [count] transfers ran, last seen running at [at]. */
data class Stopped(val at: Long, val count: Int)

/**
 * Whether the phone stopped DDM in the middle of its transfers, as makers' battery savers do
 * (and a swipe in the recent apps on some phones). While transfers run, a small mark is written
 * down now and then ([beat]) and taken away when they end ([ended]); a mark still there when the
 * app starts again means it never got to its end. Android (11 and later) says why the app
 * stopped last, which leaves out what isn't the phone's doing: a restart of the phone, an update,
 * the app's own crash. The answer is kept ([stopped]) until the person has seen it.
 */
class LastStop(
    private val context: Context,
    private val now: () -> Long = System::currentTimeMillis,
    private val boot: () -> Long = { bootOf(context) },
) {
    /** What was written last: when, how many transfers ran, and in which run of the phone. */
    data class Mark(val at: Long, val count: Int, val boot: Long)

    /** One end of the app as Android remembers it ([ApplicationExitInfo]). */
    data class Exit(val at: Long, val reason: Int)

    private val prefs = context.getSharedPreferences("last-stop", Context.MODE_PRIVATE)
    private var written = Mark(0, 0, 0)
    private val _stopped = MutableStateFlow(read())

    /** What to tell the person, or null. */
    val stopped: StateFlow<Stopped?> = _stopped.asStateFlow()

    private fun read(): Stopped? = prefs.getLong(AT, 0).takeIf { it > 0 }?.let { Stopped(it, prefs.getInt(COUNT, 1)) }

    /** Once, as the app starts, before anything runs: what the last run's mark says. */
    @Synchronized
    fun look() {
        val mark = prefs.getLong(MARK, 0).takeIf { it > 0 }?.let { Mark(it, prefs.getInt(MARK_COUNT, 1), prefs.getLong(MARK_BOOT, 0)) }
        val crashed = prefs.getBoolean(CRASHED, false)
        val found = mark?.let { judge(it, now(), boot(), updatedAt(), crashed, exits()) }
        val e = prefs.edit().remove(MARK).remove(CRASHED)
        if (found != null && now() >= prefs.getLong(QUIET, 0)) e.putLong(AT, found.at).putInt(COUNT, found.count)
        e.apply()
        _stopped.value = read()
    }

    /** [count] transfers run now: written when their number changes, and every [EVERY]. */
    @Synchronized
    fun beat(count: Int) {
        val t = now()
        if (written.count == count && t - written.at in 0 until EVERY) return
        written = Mark(t, count, boot())
        prefs.edit().putLong(MARK, t).putInt(MARK_COUNT, count).putLong(MARK_BOOT, written.boot).apply()
    }

    /** Nothing runs any more: the app may be stopped now without harm. */
    @Synchronized
    fun ended() {
        if (written.at == 0L) return
        written = Mark(0, 0, 0)
        prefs.edit().remove(MARK).apply()
    }

    /** The app is going down by its own fault: not the phone's doing. Written before the process ends. */
    fun crashing() {
        prefs.edit().putBoolean(CRASHED, true).commit()
    }

    /** The person saw it; said again only for a stop after [days] days from now. */
    fun seen(days: Int) {
        prefs.edit().remove(AT).remove(COUNT).putLong(QUIET, now() + days * 86_400_000L).apply()
        _stopped.value = null
    }

    private fun updatedAt(): Long = runCatching { context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime }.getOrDefault(0)

    /** The app's last ends, the newest first; null below Android 11, which doesn't keep them. */
    private fun exits(): List<Exit>? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return null
        return runCatching {
            context.getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(context.packageName, 0, 16)
                .filter { it.processName == context.packageName }.map { Exit(it.timestamp, it.reason) }
        }.getOrNull()
    }

    companion object {
        private const val MARK = "mark"
        private const val MARK_COUNT = "mark_count"
        private const val MARK_BOOT = "mark_boot"
        private const val CRASHED = "crashed"
        private const val AT = "at"
        private const val COUNT = "count"
        private const val QUIET = "quiet_until"

        /** How often the mark is written while the same number of transfers runs. */
        const val EVERY = 20_000L

        /** A gap the transfers hardly lost anything in: Android started the app again by itself. */
        const val GAP = 2 * 60_000L

        /**
         * Why Android says an app ended, when the app or the person's own change is behind it
         * ([ApplicationExitInfo]): its own crash or end, a permission changed, an update; and
         * memory running out, which no setting of the phone helps.
         */
        private val NOT_THE_PHONE = setOf(
            ApplicationExitInfo.REASON_EXIT_SELF,
            ApplicationExitInfo.REASON_LOW_MEMORY,
            ApplicationExitInfo.REASON_CRASH,
            ApplicationExitInfo.REASON_CRASH_NATIVE,
            ApplicationExitInfo.REASON_ANR,
            ApplicationExitInfo.REASON_INITIALIZATION_FAILURE,
            ApplicationExitInfo.REASON_PERMISSION_CHANGE,
            ApplicationExitInfo.REASON_DEPENDENCY_DIED,
            ApplicationExitInfo.REASON_PACKAGE_STATE_CHANGE,
            ApplicationExitInfo.REASON_PACKAGE_UPDATED,
        )

        /**
         * Whether the phone stopped the app that wrote [mark]: not when the phone restarted since
         * ([boot] is another run's), the app was updated since ([updatedAt]) or [crashed], not
         * when it came back within [GAP], and not for a reason of its own among [exits] (Android's
         * account; null or silent: the mark alone decides).
         */
        fun judge(mark: Mark, now: Long, boot: Long, updatedAt: Long, crashed: Boolean, exits: List<Exit>?): Stopped? {
            if (mark.boot != boot || updatedAt >= mark.at || crashed) return null
            if (now - mark.at < GAP) return null
            // The end of the run that wrote the mark: the first after it (later ones are of runs since).
            val end = exits?.filter { it.at >= mark.at - 5_000 }?.minByOrNull { it.at }
            if (end != null && end.reason in NOT_THE_PHONE) return null
            return Stopped(mark.at, mark.count.coerceAtLeast(1))
        }

        /** Which run of the phone this is: Android's count of its starts (7 and later), else about when it started. */
        fun bootOf(context: Context): Long {
            val n = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                Settings.Global.getInt(context.contentResolver, Settings.Global.BOOT_COUNT, 0)
            } else {
                0
            }
            return if (n > 0) n.toLong() else (System.currentTimeMillis() - SystemClock.elapsedRealtime()) / 600_000L
        }
    }
}
