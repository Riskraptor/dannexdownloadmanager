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
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.RequiresApi
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.paused
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.queues.Upcoming
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteJson
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.ShareBody
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

/** The notifications' buttons: pause or resume everything, try a failed download (or a post a
 *  computer found nothing in) again. */
class ActionsReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val g = context.graph
        when (intent.action) {
            PAUSE_ALL -> soon(g) { pauseAll() }
            RESUME_ALL -> soon(g) { resumeAll() }
            RETRY, RESUME, SAVE -> g.downloads.resume(intent.getLongExtra(EXTRA_ID, 0))
            PAUSE -> {
                val id = intent.getLongExtra(EXTRA_ID, 0)
                val pending = goAsync()
                g.scope.launch {
                    try {
                        g.downloads.pause(id).join()
                        // A live recording isn't paused: it ends, and its file is being made.
                        g.db.downloads().get(id)?.takeIf { it.state == DownloadState.PAUSED }?.let { g.notices.paused(it.id, it.fileName) }
                    } finally {
                        pending.finish()
                    }
                }
            }
            CANCEL -> g.downloads.remove(intent.getLongExtra(EXTRA_ID, 0), deleteFile = false)
            POST_RETRY -> {
                val computer = intent.getStringExtra(EXTRA_COMPUTER) ?: return
                val share = intent.getStringExtra(EXTRA_SHARE)
                    ?.let { runCatching { RemoteJson.decodeFromString(ShareBody.serializer(), it) }.getOrNull() } ?: return
                // Sent at once, the process kept for it a few seconds (then it goes on as it can).
                val pending = goAsync()
                val torrent = intent.getBooleanExtra(EXTRA_TORRENT, false)
                val job = g.scope.launch { sendPostAgain(g, computer, share, torrent) }
                g.scope.launch { withTimeoutOrNull(8_000) { job.join() }; pending.finish() }
            }
        }
    }

    /** [act], the process kept for it meanwhile (a widget's button may have started the app for this alone). */
    private fun soon(g: ke.co.kavangi.dannex.Graph, act: suspend ke.co.kavangi.dannex.Graph.() -> Unit) {
        val pending = goAsync()
        g.scope.launch {
            try {
                withTimeoutOrNull(8_000) { g.act() }
            } finally {
                pending.finish()
            }
        }
    }

    /** Post [share] (or a [torrent]'s link) to computer [computer] again: its notification says it
     *  looks, then what it found (PostLooks), or why it didn't go (it waits on the phone when the
     *  computer is away). */
    private suspend fun sendPostAgain(g: ke.co.kavangi.dannex.Graph, computer: String, share: ShareBody, torrent: Boolean) {
        val link = share.url.ifEmpty { share.text } // As PostLooks.Followed.link: one notification.
        // A process started for this button: its paired computers are read first.
        val c = withTimeoutOrNull(3_000) { g.computers.list.first { l -> l.any { it.caSha256 == computer } } }
            ?.firstOrNull { it.caSha256 == computer }
        val res = g.context.resources
        val notSent = res.getString(if (torrent) R.string.torrent_not_sent else R.string.post_not_sent)
        if (c == null) {
            g.notices.postNotSent(link, notSent, res.getString(R.string.fail_not_paired))
            return
        }
        g.notices.postLooking(computer, c.name, link, torrent)
        when (val r = g.computers.share(computer, share)) {
            is RemoteResult.Ok -> {
                if (r.value.look != null || r.value.torrent != null) g.postLooks.follow(computer, c.name, r.value, share)
                else g.notices.cancelPost(link) // A computer that no longer looks posts up alone.
            }
            is RemoteResult.Err -> when (r.failure) {
                // Kept on the phone (Computers.share): it goes when the computer answers.
                Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.REMOTE_OFF ->
                    g.notices.postNotSent(link, res.getString(if (torrent) R.string.torrent_waits else R.string.post_waits, c.name), res.getString(R.string.sent_waiting, c.name))
                Failure.NOT_PAIRED ->
                    g.notices.postNotSent(link, notSent, res.getString(R.string.fail_not_paired))
                else -> g.notices.postNotSent(link, notSent, res.getString(R.string.fail_could_not))
            }
        }
    }

    companion object {
        const val PAUSE_ALL = "ke.co.kavangi.dannex.PAUSE_ALL"
        const val RESUME_ALL = "ke.co.kavangi.dannex.RESUME_ALL"
        const val RETRY = "ke.co.kavangi.dannex.RETRY"
        const val POST_RETRY = "ke.co.kavangi.dannex.POST_RETRY"
        /** One download's buttons: pause, go on, stop and remove it, save a file a computer sent. */
        const val PAUSE = "ke.co.kavangi.dannex.PAUSE"
        const val RESUME = "ke.co.kavangi.dannex.RESUME"
        const val CANCEL = "ke.co.kavangi.dannex.CANCEL"
        const val SAVE = "ke.co.kavangi.dannex.SAVE"
        const val EXTRA_ID = "id"
        const val EXTRA_COMPUTER = "computer"
        const val EXTRA_SHARE = "share"
        const val EXTRA_TORRENT = "torrent"

        fun intent(context: Context, action: String, id: Long = 0, request: Int = 0): PendingIntent = PendingIntent.getBroadcast(
            context,
            request,
            Intent(context, ActionsReceiver::class.java).setAction(action).putExtra(EXTRA_ID, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /** A post's Try again (or a [torrent]'s): [share] sent to computer [computer] once more, what
         *  was shared in the intent itself (it outlives the app's process). */
        fun postRetry(context: Context, computer: String, share: ShareBody, request: Int, torrent: Boolean = false): PendingIntent = PendingIntent.getBroadcast(
            context,
            request,
            Intent(context, ActionsReceiver::class.java).setAction(POST_RETRY)
                .putExtra(EXTRA_COMPUTER, computer)
                .putExtra(EXTRA_TORRENT, torrent)
                .putExtra(EXTRA_SHARE, RemoteJson.encodeToString(ShareBody.serializer(), share)),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}

/**
 * The home screen's widget: what downloads now and at what speed, or what is paused; the queue
 * whose hour is next; buttons that pause everything or let it go on, and add a download. A tap
 * opens DDM.
 */
class ActiveWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = update(context)

    companion object {
        /** What the widget says: [running] transfers at [speed] (bytes per second), and what is ahead. */
        internal fun words(context: Context, fmt: Formats, running: Int, speed: Long, ahead: Upcoming): Pair<String, String?> {
            val res = context.resources
            val paused = if (ahead.paused > 0) res.getQuantityString(R.plurals.paused_count, ahead.paused, ahead.paused) else null
            val next = ahead.next?.words(context, fmt)
            return when {
                running > 0 -> res.getQuantityString(R.plurals.notif_active_files, running, running) + " · " + fmt.speed(speed) to (next ?: paused)
                next != null -> next to res.getQuantityString(R.plurals.files_count, ahead.next.files, ahead.next.files)
                ahead.waiting > 0 -> res.getQuantityString(R.plurals.waiting_count, ahead.waiting, ahead.waiting) to paused
                paused != null -> paused to null
                else -> context.getString(R.string.widget_idle) to null
            }
        }

        /** Show [running] transfers at [speed] (bytes per second) and what is [ahead] on every widget. */
        fun update(context: Context, running: Int = 0, speed: Long = 0, ahead: Upcoming? = null) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, ActiveWidget::class.java))
            if (ids.isEmpty()) return
            val fmt = Formats(context)
            val next = ahead ?: Upcoming.now(context.graph)
            val (text, note) = words(context, fmt, running, speed, next)
            // Pause what runs, or let go on what was paused; nothing to do: the app's own mark there.
            val pause = running > 0
            val resume = !pause && next.paused > 0
            val views = RemoteViews(context.packageName, R.layout.widget_active).apply {
                setTextViewText(R.id.widget_text, text)
                setTextViewText(R.id.widget_note, note.orEmpty())
                setViewVisibility(R.id.widget_note, if (note != null) View.VISIBLE else View.GONE)
                setViewVisibility(R.id.widget_icon, if (pause || resume) View.GONE else View.VISIBLE)
                setViewVisibility(R.id.widget_toggle, if (pause || resume) View.VISIBLE else View.GONE)
                if (pause || resume) {
                    setImageViewResource(R.id.widget_toggle, if (pause) R.drawable.ic_widget_pause else R.drawable.ic_widget_play)
                    setContentDescription(R.id.widget_toggle, context.getString(if (pause) R.string.action_pause_all else R.string.action_resume_all))
                    setOnClickPendingIntent(
                        R.id.widget_toggle,
                        ActionsReceiver.intent(context, if (pause) ActionsReceiver.PAUSE_ALL else ActionsReceiver.RESUME_ALL, request = if (pause) 10 else 11),
                    )
                }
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
 * The release page's address names the newest release, and its APK is at a fixed address. Never
 * GitHub's API: its 60 requests an hour are per address, shared by everyone behind one (a whole
 * mobile network).
 */
object Updates {
    const val APK = "https://github.com/Riskraptor/dannexdownloadmanager/releases/latest/download/dannex-android.apk"
    private const val LATEST = "https://github.com/Riskraptor/dannexdownloadmanager/releases/latest"
    private const val DOWNLOADS = "https://github.com/Riskraptor/dannexdownloadmanager/releases/download"

    /** The tag a release page's address names (`…/releases/tag/v2.4.1`): letters, digits, dots,
     *  dashes and underscores, a version after an optional `v`. */
    fun tagIn(url: String): String? {
        val path = url.substringBefore('?').trimEnd('/')
        if (!path.contains("/releases/tag/")) return null
        val tag = path.substringAfterLast("/releases/tag/")
        val ok = tag.isNotEmpty() && tag.all { it.isLetterOrDigit() || it in ".-_" } &&
            tag.trimStart('v', 'V').firstOrNull()?.isDigit() == true
        return tag.takeIf { ok }
    }

    data class Available(val version: String, val url: String)

    /** The names a release's APK for this phone may have: its processor's own (a third of the size), else the one for all. */
    fun names(abis: List<String> = android.os.Build.SUPPORTED_ABIS.toList()): List<String> =
        listOfNotNull(abis.firstOrNull()?.takeIf { a -> a.isNotEmpty() && a.all { it.isLetterOrDigit() || it in "-_" } }?.let { "dannex-android-$it.apk" }, "dannex-android.apk")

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
            if (latest == LATEST) {
                // The release page leads to `…/releases/tag/<tag>` (OkHttp follows the redirect).
                val tag = client.newCall(Request.Builder().url(LATEST).head().build()).execute().use { res ->
                    if (res.isSuccessful) tagIn(res.request.url.toString()) else null
                } ?: return@runCatching null
                if (!newer(tag, BuildConfig.VERSION_NAME)) return@runCatching null
                // Its APK at its fixed address, when the release has one: this processor's first.
                val apk = names().map { "$DOWNLOADS/$tag/$it" }.firstOrNull { apk -> client.newCall(Request.Builder().url(apk).head().build()).execute().use { it.isSuccessful } }
                return@runCatching apk?.let { Available(tag.removePrefix("v"), it) }
            }
            // A debug build's test server: a release as GitHub's API words it.
            val req = Request.Builder().url(latest).header("Accept", "application/vnd.github+json").build()
            client.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return@use null
                val o = kotlinx.serialization.json.Json.parseToJsonElement(res.body.string()) as? JsonObject ?: return@use null
                val tag = (o["tag_name"] as? JsonPrimitive)?.contentOrNull ?: return@use null
                val apk = names().firstNotNullOfOrNull { name ->
                    (o["assets"] as? JsonArray)?.firstOrNull { a -> ((a as? JsonObject)?.get("name") as? JsonPrimitive)?.contentOrNull == name } as? JsonObject
                }
                // The release's own file (its address pinned to that version), else the latest's.
                val url = (apk?.get("browser_download_url") as? JsonPrimitive)?.contentOrNull ?: APK
                if (apk != null && newer(tag, BuildConfig.VERSION_NAME)) Available(tag.removePrefix("v"), url) else null
            }
        }.getOrNull()
    }
}
