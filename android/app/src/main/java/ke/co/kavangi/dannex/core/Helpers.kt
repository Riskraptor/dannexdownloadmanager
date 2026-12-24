package ke.co.kavangi.dannex.core

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings

/**
 * The pages of Android's settings a stuck person needs, opened from where DDM says what is
 * wrong: notifications, installing apps, the battery, storage, Wi-Fi. Each falls back to DDM's
 * own app page where a phone lacks the page.
 */
object SystemPages {
    private fun open(context: Context, intent: Intent) {
        try {
            context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            appDetails(context)
        } catch (_: SecurityException) {
            appDetails(context)
        }
    }

    fun appDetails(context: Context) = runCatching {
        context.startActivity(
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    /** DDM's notifications (Android 8 and later have a page of their own). */
    fun notifications(context: Context) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        open(context, Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
    } else {
        appDetails(context)
    }

    /** "Install unknown apps" for DDM (Android 8 and later), so an app a computer sent installs. */
    fun installApps(context: Context) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        open(context, Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")))
    } else {
        open(context, Intent(Settings.ACTION_SECURITY_SETTINGS))
    }

    fun canInstallApps(context: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.O || context.packageManager.canRequestPackageInstalls()

    /** Whether Android may stop DDM's transfers to save the battery. */
    fun batteryRestricted(context: Context): Boolean {
        val pm = context.getSystemService(PowerManager::class.java) ?: return false
        return !pm.isIgnoringBatteryOptimizations(context.packageName) || backgroundForbidden(context)
    }

    /** Whether DDM may not run in the background at all: "Restricted" on its battery page (Android 9 and later). */
    private fun backgroundForbidden(context: Context): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && context.getSystemService(ActivityManager::class.java)?.isBackgroundRestricted == true

    /**
     * Ask Android to let DDM's transfers run in the background (the person decides there). Where
     * "Restricted" was chosen before, that question doesn't lift it: DDM's page in the phone's
     * settings, where its battery choice is.
     */
    @SuppressLint("BatteryLife")
    fun allowBackground(context: Context) {
        if (backgroundForbidden(context)) {
            appDetails(context)
        } else {
            open(context, Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}")))
        }
    }

    /** "Alarms & reminders" for DDM (Android 12 and later): queues then start on the minute. */
    fun exactAlarms(context: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            open(context, Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:${context.packageName}")))
        }
    }

    fun storage(context: Context) = open(context, Intent(Settings.ACTION_INTERNAL_STORAGE_SETTINGS))

    fun wifi(context: Context) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        open(context, Intent(Settings.Panel.ACTION_WIFI))
    } else {
        open(context, Intent(Settings.ACTION_WIFI_SETTINGS))
    }
}
