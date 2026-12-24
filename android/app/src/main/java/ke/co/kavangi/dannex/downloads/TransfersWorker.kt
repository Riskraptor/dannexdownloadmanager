package ke.co.kavangi.dannex.downloads

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.annotation.VisibleForTesting
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.UUID
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.core.ActiveWidget
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.queues.Upcoming
import ke.co.kavangi.dannex.queues.words
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/**
 * Keeps the phone's downloads and torrents running while the app is in the background or was
 * closed: a foreground service (its notification shows what runs) for as long as anything runs.
 * WorkManager starts it again after the app was killed or the phone restarted. Where Android
 * doesn't let the service start (from the background since Android 12, after six hours in a day
 * since Android 15), the transfers go on as an ordinary job, which Android may pause now and then,
 * and a notification says that opening DDM lifts that.
 */
class TransfersWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {

    override suspend fun getForegroundInfo(): ForegroundInfo = info()

    private fun info(): ForegroundInfo {
        val n = running(applicationContext.graph)
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(Notices.ACTIVE_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(Notices.ACTIVE_ID, n)
        }
    }

    /** In front, its notification as things are now; false when Android refuses. */
    private suspend fun front(): Boolean = try {
        setForeground(info())
        true
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        // ForegroundServiceStartNotAllowedException (12 and later), or a maker's own refusal.
        Log.i(TAG, "The transfers' service may not start now: ${e.javaClass.simpleName}")
        refused = SystemClock.elapsedRealtime()
        // One Android brought back by itself would stay, its notification standing still.
        runCatching { applicationContext.stopService(Intent().setClassName(applicationContext, SERVICE)) }
        false
    }

    override suspend fun doWork(): Result {
        val g = applicationContext.graph
        owner.set(id)
        try {
            g.downloads.poke()
            g.uploads.poke()
            if (!keep(g)) ask(g.context, front = false, replace = true)
        } finally {
            owner.compareAndSet(id, null)
            // Written once more just as Android ended the service: it goes with it (while the
            // service is in front, Android leaves its notification alone).
            g.notices.cancelActive()
            // Android 15's six hours: not asked for again before the app is opened (it would be refused).
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && stopReason == WorkInfo.STOP_REASON_FOREGROUND_SERVICE_TIMEOUT) {
                Log.i(TAG, "The day's time in the foreground is used up")
                setSpent(g.context, true)
            }
            ActiveWidget.update(applicationContext)
        }
        g.torrents.flush()
        return Result.success()
    }

    /**
     * Until nothing runs and nothing is about to (true): once a second, the notification and
     * whether to stay. False when this run was asked for in front and isn't let there: it must
     * end and be asked for again as an ordinary job, for WorkManager takes a work that tried to
     * be in front as being there, and no longer heeds Android stopping its job; the app would
     * then be put to sleep in the middle of a download, with nothing left to wake it.
     */
    private suspend fun keep(g: Graph): Boolean {
        val ordinary = inputData.getBoolean(ORDINARY, false)
        var front = false
        var behind = 0
        var idle = 0
        while (!isStopped) {
            val busy = g.busy()
            idle = if (busy) 0 else idle + 1
            // Done (a new download starts the service again), or waiting for longer than it is worth staying.
            if (idle >= Upkeep.IDLE && idle >= Upkeep.patience(front, g.waitsFor())) break
            if (front) {
                // Not by setForeground again: Android keeps each of those orders for as long as
                // the service runs, and gives it back that much later after the app was ended.
                g.notices.showActive(running(g))
            } else if (mayTry(g)) {
                front = front()
                if (front) g.notices.cancelBehind() else return false
            } else if (!ordinary) {
                return false
            }
            behind = if (front || !busy) 0 else behind + 1
            if (behind == Upkeep.BEHIND) g.notices.behind()
            delay(1_000)
        }
        g.notices.cancelBehind()
        return true
    }

    companion object {
        private const val TAG = "DdmTransfers"
        private const val NAME = "ddm-transfers"
        private const val CHECK = "ddm-sent-check"

        /** WorkManager's foreground service, which carries ours. */
        private const val SERVICE = "androidx.work.impl.foreground.SystemForegroundService"

        /** Whether a work was asked for as an ordinary job (given the network), not to be in front. */
        private const val ORDINARY = "ordinary"

        /** The work that runs now. */
        private val owner = AtomicReference<UUID?>()

        /** When Android last refused the service (since the phone's start; 0: not since the app was opened). */
        @Volatile
        private var refused = 0L

        /** Until when (since the phone's start) Android lets the service start from the background: after an update, a restart, the last screen. */
        @Volatile
        @VisibleForTesting
        internal var letIn = 0L

        private fun prefs(context: Context) = context.getSharedPreferences("transfers", Context.MODE_PRIVATE)

        /** Until when (wall clock) Android 15's six hours a day of this service are used up; opening the app gives them back. */
        private fun spentUntil(context: Context) = prefs(context).getLong("spent_until", 0)

        private fun setSpent(context: Context, spent: Boolean) {
            if (!spent && spentUntil(context) == 0L) return
            prefs(context).edit().putLong("spent_until", if (spent) System.currentTimeMillis() + 24 * 3_600_000L else 0L).apply()
        }

        /** When the service was last asked for, and whether it could start in front then. */
        @Volatile
        private var asked = 0L

        @Volatile
        private var askedInFront = false

        private fun mayStart(g: Graph) = Upkeep.mayStart(
            Build.VERSION.SDK_INT,
            onScreen = g.onScreen,
            exempt = mayFromBehind(g.context),
            spent = System.currentTimeMillis() < spentUntil(g.context),
        )

        /** Whether Android lets the service start behind other apps now: allowed by the person, for a moment, or back by itself. */
        internal fun mayFromBehind(context: Context): Boolean =
            !SystemPages.batteryRestricted(context) || SystemClock.elapsedRealtime() < letIn || cameBack(context)

        /**
         * Whether the service is in front already, or about to be, without this process: after
         * Android (or the phone's battery saver) ended the app, it brings the service back by
         * itself with the notification of that moment, and nobody here knows of it. Our work
         * takes it over, and so the transfers go on at full speed, and it ends with them.
         */
        @Suppress("DEPRECATION") // Still answers for an app's own services, which is what is asked.
        private fun cameBack(context: Context): Boolean = runCatching {
            context.getSystemService(ActivityManager::class.java).getRunningServices(Int.MAX_VALUE).any {
                it.service.className == SERVICE && it.service.packageName == context.packageName && (it.foreground || it.restarting != 0L)
            }
        }.getOrDefault(false)

        /** [mayStart], and not refused a moment ago (a maker may refuse what Android allows). */
        private fun mayTry(g: Graph) =
            mayStart(g) && (refused == 0L || SystemClock.elapsedRealtime() - refused > Upkeep.AGAIN * 1_000L)

        /** The app is on the screen: its service may start, whatever kept it back. */
        fun shown(g: Graph) {
            setSpent(g.context, false)
            refused = 0
            asked = 0
            g.notices.cancelBehind()
        }

        /**
         * Android lets the service start from the background for some seconds now: the app was
         * updated, the phone restarted, or the last of the app's screens was just left (a link
         * shared to DDM: its sheet is gone before a slow phone has the service ready).
         */
        fun letInForAMoment() {
            letIn = SystemClock.elapsedRealtime() + 8_000
        }

        /** The transfers' one notification: what runs, how fast, how far. */
        internal fun running(g: Graph): android.app.Notification {
            val (files, speed, bytes) = g.downloads.totals()
            val torrents = g.torrents.torrents.value.filter { it.active }
            val all = speed + torrents.sumOf { it.downSpeed }
            val ahead = Upcoming.now(g)
            ActiveWidget.update(g.context, files + torrents.size, all, ahead)
            return g.notices.active(
                files, torrents.size, all,
                bytes.first + torrents.sumOf { it.done }, bytes.second + torrents.sumOf { it.size },
                waiting = g.waitsFor().takeUnless { g.busy() }.orEmpty(),
                next = ahead.next?.words(g.context, g.notices.fmt),
            )
        }

        /** Make sure the service runs (no-op while it does). */
        fun keepAlive(g: Graph) {
            if (owner.get() != null) return
            val front = mayTry(g)
            // Asked a moment ago: it is about to start (a transfer asks twice a second).
            if (asked != 0L && SystemClock.elapsedRealtime() - asked < 10_000 && (askedInFront || !front)) return
            // One waiting from before (for a network, for its turn after being stopped) gives way to one that starts now.
            ask(g.context, front, replace = front)
        }

        /**
         * Ask WorkManager for the service. To be in front, it asks for no network: work that needs
         * one is stopped the moment it goes, and the service with it, which couldn't start again
         * behind another app. As an ordinary job it does ask, for Android lets a sleeping phone's
         * app reach the network only in a job that needs it.
         */
        private fun ask(context: Context, front: Boolean, replace: Boolean) {
            asked = SystemClock.elapsedRealtime()
            askedInFront = front
            val request = OneTimeWorkRequestBuilder<TransfersWorker>()
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .apply { if (!front) setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()) }
                .setInputData(workDataOf(ORDINARY to !front))
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(NAME, if (replace) ExistingWorkPolicy.REPLACE else ExistingWorkPolicy.KEEP, request)
        }

        /** What each kind of transfer is to be woken by, as last told ([wakeFor]), and what Android was asked for. */
        private val wakes = HashMap<String, Set<Upkeep.Wake>>()
        private var awaited: Set<Upkeep.Wake>? = null

        /** Transfers of [kind] that wait are woken by [by] with the app closed ([Upkeep.wakes]). */
        @Synchronized
        internal fun wakeFor(context: Context, kind: String, by: Set<Upkeep.Wake>) {
            wakes[kind] = by
            val wanted = wakes.values.flatten().toSet()
            if (wanted == awaited) return
            val before = awaited ?: Upkeep.Wake.entries.toSet()
            awaited = wanted
            val wm = WorkManager.getInstance(context)
            for (w in before - wanted) wm.cancelUniqueWork(nameOf(w))
            for (w in wanted) {
                val request = OneTimeWorkRequestBuilder<WakeWorker>()
                    .setConstraints(constraints(w))
                    .setInitialDelay(if (w == Upkeep.Wake.ROOM) 60L else 0L, TimeUnit.SECONDS)
                    .setBackoffCriteria(BackoffPolicy.LINEAR, 5, TimeUnit.MINUTES)
                    .build()
                wm.enqueueUniqueWork(nameOf(w), ExistingWorkPolicy.KEEP, request)
            }
        }

        private fun nameOf(w: Upkeep.Wake) = "ddm-wake-${w.name.lowercase()}"

        private fun constraints(w: Upkeep.Wake): Constraints = Constraints.Builder().apply {
            when (w) {
                Upkeep.Wake.NETWORK -> setRequiredNetworkType(NetworkType.CONNECTED)
                Upkeep.Wake.WIFI -> setRequiredNetworkType(NetworkType.UNMETERED)
                Upkeep.Wake.NOT_ROAMING -> setRequiredNetworkType(NetworkType.NOT_ROAMING)
                Upkeep.Wake.CHARGER -> setRequiresCharging(true)
                Upkeep.Wake.ROOM -> setRequiresStorageNotLow(true)
            }
        }.build()

        /** Every 15 minutes or so, files the paired computers sent are looked for. */
        fun scheduleSentCheck(context: Context, on: Boolean) {
            val wm = WorkManager.getInstance(context)
            if (!on) {
                wm.cancelUniqueWork(CHECK)
                return
            }
            val request = PeriodicWorkRequestBuilder<SentCheckWorker>(15, TimeUnit.MINUTES)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .build()
            wm.enqueueUniquePeriodicWork(CHECK, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}

/**
 * Asks each paired computer for its list once, so a file it sent is saved even with the app
 * closed, and lets what goes to one try again.
 */
class SentCheckWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val g = applicationContext.graph
        if (g.computers.list.value.isEmpty() && g.db.computers().all().isEmpty()) return Result.success()
        g.computers.refresh()
        g.downloads.poke()
        g.uploads.tryAgain()
        // The answers come on the computers' own pollers; a few seconds for them to arrive.
        delay(8_000)
        return Result.success()
    }
}

/**
 * What a waiting transfer waited for came back with the app closed: the queue looks again, and
 * the transfers' service takes over. Something that still waits (a Wi-Fi that didn't have its
 * computer, room that isn't enough) is looked at again later.
 */
class WakeWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val g = applicationContext.graph
        g.downloads.poke()
        // The queue looks on its own thread; torrents take a few seconds to load.
        delay(5_000)
        return if (g.waitsFor().isEmpty()) Result.success() else Result.retry()
    }
}
