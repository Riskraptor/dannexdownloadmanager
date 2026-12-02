package ke.co.kavangi.dannex.core

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.service.quicksettings.TileService
import android.widget.RemoteViews
import androidx.annotation.RequiresApi
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.graph
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

/** The notifications' buttons: pause or resume everything, try a failed download again. */
class ActionsReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val g = context.graph
        when (intent.action) {
            PAUSE_ALL -> g.downloads.pauseAll()
            RESUME_ALL -> g.downloads.resumeAll()
            RETRY -> g.downloads.resume(intent.getLongExtra(EXTRA_ID, 0))
        }
    }

    companion object {
        const val PAUSE_ALL = "ke.co.kavangi.dannex.PAUSE_ALL"
        const val RESUME_ALL = "ke.co.kavangi.dannex.RESUME_ALL"
        const val RETRY = "ke.co.kavangi.dannex.RETRY"
        const val EXTRA_ID = "id"

        fun intent(context: Context, action: String, id: Long = 0, request: Int = 0): PendingIntent = PendingIntent.getBroadcast(
            context,
            request,
            Intent(context, ActionsReceiver::class.java).setAction(action).putExtra(EXTRA_ID, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}

/** The home screen's widget: what downloads now, at what speed; a tap opens DDM. */
class ActiveWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = update(context)

    companion object {
        /** Show [running] downloads at [speed] (bytes per second) on every widget. */
        fun update(context: Context, running: Int = 0, speed: Long = 0) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, ActiveWidget::class.java))
            if (ids.isEmpty()) return
            val fmt = Formats(context)
            val views = RemoteViews(context.packageName, R.layout.widget_active).apply {
                setTextViewText(
                    R.id.widget_text,
                    if (running > 0) context.resources.getQuantityString(R.plurals.notif_active_files, running, running) + " · " + fmt.speed(speed)
                    else context.getString(R.string.widget_idle),
                )
                setOnClickPendingIntent(
                    R.id.widget_root,
                    PendingIntent.getActivity(
                        context, 7, Intent(context, MainActivity::class.java).setAction(MainActivity.ACTION_SHOW),
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                    ),
                )
                setOnClickPendingIntent(
                    R.id.widget_add,
                    PendingIntent.getActivity(
                        context, 8, Intent(context, MainActivity::class.java).setAction(MainActivity.ACTION_ADD),
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                    ),
                )
            }
            manager.updateAppWidget(ids, views)
        }
    }
}

/** A Quick Settings tile: add a download from anywhere on the phone. */
@RequiresApi(Build.VERSION_CODES.N)
class AddTile : TileService() {
    override fun onClick() {
        val intent = Intent(this, MainActivity::class.java).setAction(MainActivity.ACTION_ADD).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 9, intent, PendingIntent.FLAG_IMMUTABLE))
        } else {
            @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated")
            startActivityAndCollapse(intent)
        }
    }
}

/**
 * A newer version of the app on DDM's releases page (GitHub's latest release, its
 * `dannex-android.apk`): looked for once a day while the app is used, when the person allows it.
 */
object Updates {
    const val APK = "https://github.com/Riskraptor/dannexdownloadmanager/releases/latest/download/dannex-android.apk"
    private const val LATEST = "https://api.github.com/repos/Riskraptor/dannexdownloadmanager/releases/latest"

    data class Available(val version: String, val url: String)

    /** Whether version [a] (`2.1.0`, `v2.2`) is newer than [b]. */
    fun newer(a: String, b: String): Boolean {
        fun parts(v: String) = v.trim().removePrefix("v").substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        val x = parts(a)
        val y = parts(b)
        for (i in 0 until maxOf(x.size, y.size)) {
            val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }
            if (d != 0) return d > 0
        }
        return false
    }

    /** Where releases are looked for: GitHub's latest release; in a debug build, the address in
     *  the app's `files/update-source` when there is one (`adb shell run-as`), to try an update
     *  end to end against a test server. */
    fun source(context: android.content.Context): String =
        if (!BuildConfig.DEBUG) LATEST else java.io.File(context.filesDir, "update-source").takeIf { it.exists() }
            ?.readText()?.trim()?.takeIf { it.startsWith("http") } ?: LATEST

    suspend fun check(latest: String = LATEST): Available? = withContext(Dispatchers.IO) {
        runCatching {
            val client = OkHttpClient.Builder().callTimeout(15, TimeUnit.SECONDS).build()
            val req = Request.Builder().url(latest).header("Accept", "application/vnd.github+json").build()
            client.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return@use null
                val o = kotlinx.serialization.json.Json.parseToJsonElement(res.body.string()) as? JsonObject ?: return@use null
                val tag = (o["tag_name"] as? JsonPrimitive)?.contentOrNull ?: return@use null
                val apk = (o["assets"] as? JsonArray)?.firstOrNull { a ->
                    ((a as? JsonObject)?.get("name") as? JsonPrimitive)?.contentOrNull == "dannex-android.apk"
                } as? JsonObject
                // The release's own file (its address pinned to that version), else the latest's.
                val url = (apk?.get("browser_download_url") as? JsonPrimitive)?.contentOrNull ?: APK
                if (apk != null && newer(tag, BuildConfig.VERSION_NAME)) Available(tag.removePrefix("v"), url) else null
            }
        }.getOrNull()
    }
}
