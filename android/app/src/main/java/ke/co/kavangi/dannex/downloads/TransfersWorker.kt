package ke.co.kavangi.dannex.downloads

import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import ke.co.kavangi.dannex.DdmApp
import ke.co.kavangi.dannex.core.ActiveWidget
import kotlinx.coroutines.delay
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Keeps the phone's downloads and torrents running while the app is in the background or was
 * closed: a foreground service (its notification shows what runs) for as long as anything runs.
 * WorkManager starts it again after the app was killed or the phone restarted, once there is a
 * network (Wi-Fi, when only Wi-Fi is allowed).
 */
class TransfersWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {

    override suspend fun getForegroundInfo(): ForegroundInfo = info()

    private fun info(): ForegroundInfo {
        val g = (applicationContext as DdmApp).graph
        val (files, speed, bytes) = g.downloads.totals()
        val torrents = g.torrents.torrents.value.filter { it.active }
        ActiveWidget.update(applicationContext, files + torrents.size, speed + torrents.sumOf { it.downSpeed })
        val n = g.notices.active(
            files,
            torrents.size,
            speed + torrents.sumOf { it.downSpeed },
            bytes.first + torrents.sumOf { it.done },
            bytes.second + torrents.sumOf { it.size },
        )
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(Notices.ACTIVE_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(Notices.ACTIVE_ID, n)
        }
    }

    override suspend fun doWork(): Result {
        val g = (applicationContext as DdmApp).graph
        running.set(true)
        try {
            // Background starts of a foreground service are refused on newer Androids: then the
            // work runs as long as the system lets this job run, and is taken up again later.
            runCatching { setForeground(info()) }
            g.downloads.poke()
            g.uploads.poke()
            var idle = 0
            while (!isStopped) {
                val busy = g.downloads.busy() || g.torrents.busy() || g.uploads.busy()
                idle = if (busy) 0 else idle + 1
                // Nothing for a few seconds: done (a new download starts the service again).
                if (idle >= 3) break
                runCatching { setForeground(info()) }
                delay(1_000)
            }
        } finally {
            running.set(false)
            ActiveWidget.update(applicationContext)
        }
        g.torrents.flush()
        return Result.success()
    }

    companion object {
        private const val NAME = "ddm-transfers"
        private const val CHECK = "ddm-sent-check"
        private val running = AtomicBoolean(false)

        /** Make sure the service runs (no-op while it does). */
        fun keepAlive(context: Context, wifiOnly: Boolean) {
            if (running.get()) return
            val request = OneTimeWorkRequestBuilder<TransfersWorker>()
                .setConstraints(
                    Constraints.Builder()
                        .setRequiredNetworkType(if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
                        .build(),
                )
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(NAME, ExistingWorkPolicy.KEEP, request)
        }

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

/** Asks each paired computer for its list once, so a file it sent is saved even with the app closed. */
class SentCheckWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val g = (applicationContext as DdmApp).graph
        if (g.computers.list.value.isEmpty() && g.db.computers().all().isEmpty()) return Result.success()
        g.computers.refresh()
        // The answers come on the computers' own pollers; a few seconds for them to arrive.
        delay(8_000)
        return Result.success()
    }
}
