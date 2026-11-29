package com.example.downloads

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import com.example.MainActivity
import com.example.R

/**
 * Manages notification channels and notifications for downloads, sent desktop files, and APK installs.
 */
class NotificationHelper(private val context: Context) {

    private val manager =
        context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    fun ensureChannels() {
        val downloadsChannel = NotificationChannel(
            CHANNEL_DOWNLOADS,
            context.getString(R.string.channel_downloads_name),
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = context.getString(R.string.channel_downloads_desc)
        }

        val sentChannel = NotificationChannel(
            CHANNEL_SENT_FILES,
            context.getString(R.string.channel_sent_name),
            NotificationManager.IMPORTANCE_DEFAULT
        ).apply {
            description = context.getString(R.string.channel_sent_desc)
        }

        val playerChannel = NotificationChannel(
            CHANNEL_PLAYER,
            context.getString(R.string.channel_player_name),
            NotificationManager.IMPORTANCE_LOW
        ).apply {
            description = context.getString(R.string.channel_player_desc)
        }

        manager.createNotificationChannels(listOf(downloadsChannel, sentChannel, playerChannel))
    }

    fun buildDownloadProgressNotification(
        fileName: String,
        downloadedBytes: Long,
        totalBytes: Long,
        speedBytesPerSec: Long
    ): Notification {
        val openIntent = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )

        val progressMax = if (totalBytes > 0L) 1000 else 0
        val progressVal = if (totalBytes > 0L) {
            ((downloadedBytes.toDouble() / totalBytes.toDouble()) * 1000).toInt().coerceIn(0, 1000)
        } else {
            0
        }

        val text = if (totalBytes > 0L) {
            "${DownloadPlanner.formatBytes(downloadedBytes)} / ${DownloadPlanner.formatBytes(totalBytes)} • ${
                DownloadPlanner.formatSpeed(speedBytesPerSec)
            }"
        } else {
            "${DownloadPlanner.formatBytes(downloadedBytes)} • ${DownloadPlanner.formatSpeed(speedBytesPerSec)}"
        }

        return NotificationCompat.Builder(context, CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(context.getString(R.string.notif_downloading_title, fileName))
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setProgress(progressMax, progressVal, totalBytes <= 0L)
            .setContentIntent(openIntent)
            .build()
    }

    fun notifyDownloadComplete(
        notificationId: Int,
        fileName: String,
        isFromDesktop: Boolean,
        computerName: String?,
        isApk: Boolean,
        contentUri: Uri?
    ) {
        if (!canPostNotifications()) return

        val clickIntent = if (isApk && contentUri != null) {
            Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(contentUri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
        } else {
            Intent(context, MainActivity::class.java)
        }

        val pendingIntent = PendingIntent.getActivity(
            context,
            notificationId,
            clickIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )

        val channel = if (isFromDesktop) CHANNEL_SENT_FILES else CHANNEL_DOWNLOADS
        val title = when {
            isApk -> context.getString(R.string.notif_apk_ready_title)
            isFromDesktop && !computerName.isNullOrBlank() ->
                context.getString(R.string.notif_sent_received_title, computerName)
            else -> context.getString(R.string.notif_download_complete, fileName)
        }
        val body = if (isFromDesktop) {
            context.getString(R.string.notif_sent_received_body, fileName)
        } else {
            fileName
        }

        val builder = NotificationCompat.Builder(context, channel)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle(title)
            .setContentText(body)
            .setAutoCancel(true)
            .setContentIntent(pendingIntent)

        if (isApk && contentUri != null) {
            builder.addAction(
                0,
                context.getString(R.string.action_install),
                pendingIntent
            )
        }

        manager.notify(notificationId, builder.build())
    }

    fun notifyDownloadFailed(notificationId: Int, fileName: String) {
        if (!canPostNotifications()) return
        val pendingIntent = PendingIntent.getActivity(
            context,
            notificationId,
            Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val notification = NotificationCompat.Builder(context, CHANNEL_DOWNLOADS)
            .setSmallIcon(android.R.drawable.stat_notify_error)
            .setContentTitle(context.getString(R.string.notif_download_failed, fileName))
            .setContentText(fileName)
            .setAutoCancel(true)
            .setContentIntent(pendingIntent)
            .build()
        manager.notify(notificationId, notification)
    }

    private fun canPostNotifications(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }

    companion object {
        const val CHANNEL_DOWNLOADS = "ddm_downloads"
        const val CHANNEL_SENT_FILES = "ddm_sent_files"
        const val CHANNEL_PLAYER = "ddm_player"
    }
}
