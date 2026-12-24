package ke.co.kavangi.dannex

import android.app.Application
import android.content.Context
import android.os.Build
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import ke.co.kavangi.dannex.core.ActiveWidget
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.BrowserDb
import ke.co.kavangi.dannex.browser.BrowserSettings
import ke.co.kavangi.dannex.browser.BrowserSettingsStore
import ke.co.kavangi.dannex.browser.MadeFile
import ke.co.kavangi.dannex.browser.Saves
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.core.LastStop
import ke.co.kavangi.dannex.core.NetworkMonitor
import ke.co.kavangi.dannex.core.NetworkMoves
import ke.co.kavangi.dannex.core.SelfUpdate
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.SettingsStore
import ke.co.kavangi.dannex.data.WhenDone
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Notices
import ke.co.kavangi.dannex.downloads.Restarted
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.TransfersWorker
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.queues.Upcoming
import ke.co.kavangi.dannex.queues.queueEnded
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Discovery
import ke.co.kavangi.dannex.remote.Outbox
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.TokenVault
import ke.co.kavangi.dannex.torrent.TorrentEngine
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.video.PhoneLooker
import ke.co.kavangi.dannex.video.Plays
import ke.co.kavangi.dannex.video.Remembered
import ke.co.kavangi.dannex.video.ToolHome
import ke.co.kavangi.dannex.video.ToolUpdates
import ke.co.kavangi.dannex.video.Tools
import ke.co.kavangi.dannex.video.VideoDesk
import ke.co.kavangi.dannex.video.VideoTransfers
import ke.co.kavangi.dannex.video.Works
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/** Everything the app is made of, made once per process. */
class Graph(val context: Context) {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    val db = Db.open(context)
    val settings = SettingsStore(context, scope)
    val network = NetworkMonitor(context)
    val notices = Notices(context) { settings.flow.value }.apply { createChannels() }
    val storage = Storage(context) { settings.flow.value.minFreeMb * ke.co.kavangi.dannex.downloads.Rules.MB }
    val moves = NetworkMoves(network.state, scope)
    val client = RemoteClient(sockets = moves.sockets)
    val vault = TokenVault()
    val discovery = Discovery(context, scope)
    val outbox = Outbox(File(context.filesDir, "outbox.json"))

    /** Whether the phone stopped the app in the middle of its transfers (told on the Phone tab). */
    val lastStop = LastStop(context).apply { look() }
    private val restarted = Restarted(context)
    private val watching = AtomicBoolean(false)

    private val keepAlive: () -> Unit = {
        watch()
        TransfersWorker.keepAlive(this)
    }

    /** Whether any transfer runs, or can run now. */
    fun busy(): Boolean = downloads.busy() || torrents.busy() || uploads.busy()

    /** What the transfers that can't run now wait for. */
    fun waitsFor(): Set<Hold> = downloads.waitsFor() + torrents.waitsFor()

    /** While transfers run: written down that they do, so a stop in their middle is noticed ([LastStop]). */
    private fun watch() {
        if (!watching.compareAndSet(false, true)) return
        scope.launch {
            try {
                var still = 0
                while (still < 3) {
                    still = if (busy()) 0 else still + 1
                    val n = downloads.totals().first + torrents.torrents.value.count { it.active } + uploads.live.value.size
                    if (still == 0) lastStop.beat(n.coerceAtLeast(1))
                    delay(2_000)
                }
            } finally {
                lastStop.ended()
                watching.set(false)
            }
        }
    }

    val computers: Computers by lazy {
        Computers(
            db.computers(), client, vault, discovery, network.state, outbox, scope,
            onSent = { c, t, sent -> downloads.receive(c, t, sent) },
            // From anywhere only while Settings → Computers allows it (else the home network only).
            tunnelPort = { node, known -> if (settings.flow.value.reachAnywhere) ke.co.kavangi.dannex.remote.Tunnel.portFor(context, node, known) else 0 },
            myNode = { ke.co.kavangi.dannex.remote.Tunnel.ensureStarted(context) },
            tunnelWay = { node -> ke.co.kavangi.dannex.remote.Tunnel.way(node) },
            onOutbox = { c, t, items -> downloads.receiveOutbox(c, t, items) },
            onPostSent = { c, share, answer -> postLooks.follow(c.caSha256, c.name, answer, share) },
            book = ke.co.kavangi.dannex.remote.ReachBook(File(context.filesDir, "reach.json")),
        )
    }

    /** Posts and torrents sent to a computer, followed until it says what came of them; one that ends
     *  while the share sheet isn't showing it is said in a notification. */
    val postLooks: ke.co.kavangi.dannex.remote.PostLooks by lazy {
        ke.co.kavangi.dannex.remote.PostLooks(
            scope,
            ask = { c, look -> computers.postLook(c, look) },
            told = computers.postAnswers,
            onEnded = { f -> if (settings.flow.value.notifications) notices.postLooked(f) },
            // A Try again's "looking" notification goes with it.
            onDropped = { f -> notices.cancelPost(f.key) },
        )
    }

    val queues = Queues(db.queues(), db.downloads(), mirror = { q ->
        // The main queue's hours, as Settings had them before there were queues.
        settings.update { it.copy(scheduleOn = q.timed && q.stops, scheduleStart = q.startMinute, scheduleEnd = q.stopMinute, scheduleDays = q.days) }
    })

    /** A queue's list is done: told, or everything else paused and that told, as it says. */
    private suspend fun queueEnded(e: Queues.Ended) {
        if (e.queue.whenDone == WhenDone.NOTHING) return
        val stopped = if (e.queue.whenDone == WhenDone.STOP_ALL) pauseAll() else 0
        notices.queueEnded(e, stopped)
    }

    /** Pause every download and torrent on the phone; how many ran or were to. */
    suspend fun pauseAll(): Int {
        val waiting = db.downloads().runnable().size
        val running = torrents.torrents.value.filter { it.active || it.phase == TorrentPhase.WAITING_WIFI }
        downloads.pauseAll().join()
        running.forEach { torrents.pause(it.hash) }
        return waiting + running.size
    }

    /** Let everything that was paused, or failed, go on. */
    suspend fun resumeAll() {
        downloads.resumeAll().join()
        torrents.torrents.value.filter { it.phase == TorrentPhase.PAUSED }.forEach { torrents.resume(it.hash) }
    }

    /**
     * Every setting at once (a settings file read, Reset): the main queue takes the hours in
     * [next]. The [browser]'s change with them. Answers what puts all back as it was.
     */
    suspend fun replaceSettings(next: Settings, browser: (BrowserSettings) -> BrowserSettings): suspend () -> Unit {
        val before = settings.current()
        val browserBefore = browserSettings.current()
        browserSettings.update(browser)
        val main = queues.main
        settings.replace(next)
        queues.adopt(next)
        return {
            settings.replace(before)
            browserSettings.update { browserBefore }
            queues.change(QueueEntity.MAIN) { main }
        }
    }

    val downloads: Downloads by lazy {
        Downloads(
            context, db.downloads(), db.taken(), storage, settings.flow, network.state, network.batterySaver, notices,
            { computers }, keepAlive, scope, network.charging, moves,
            beforeStart = {
                settings.loaded()
                if (restarted.waits(settings.flow.value)) db.downloads().runnable().forEach { db.downloads().setState(it.id, DownloadState.PAUSED) }
            },
            queues = queues,
            queueEnded = ::queueEnded,
            own = { videos },
        )
    }

    // ---- videos on the phone (video/) ----------------------------------------------------------

    private val videoTools by lazy { Tools(ToolHome.of(context)) }
    private val readerUpdates by lazy {
        ToolUpdates(videoTools, downloads.web, key = { context.resources.openRawResource(R.raw.reader_release_key).use { it.readBytes() } })
    }

    /** The videos and songs of pages: looked up, offered, saved. */
    val video: VideoDesk by lazy {
        val plays = Plays(context)
        VideoDesk(
            PhoneLooker(videoTools, downloads.web) { downloads.userAgent }, videoTools, Remembered(File(context.filesDir, "video-choices.json")),
            quality = { settings.flow.value.videoQuality }, plays = plays::shows, phone = { context.resources.configuration.let { androidx.core.os.ConfigurationCompat.getLocales(it)[0] } ?: java.util.Locale.getDefault() },
            adder = { n ->
                downloads.add(
                    n.url, title = n.title, referer = n.page.referer ?: n.page.url, cookies = n.page.cookies, startNow = n.startNow, folderUri = n.folderUri, duplicates = n.duplicates,
                    name = n.name, userAgent = n.page.userAgent, queueId = n.queueId, page = n.page.url, media = n.wanted.encode(),
                    privately = n.page.privately,
                )
            },
            used = { scope.launch { lookForReader(24 * 3600_000L) } },
            renewed = { lookForReader(3600_000L) },
        )
    }

    /** Cookies lent to a look at a page, left by one that never ended. Also when sites are forgotten. */
    fun clearVideoCookies() = videoTools.cookies.clear()

    private val videos by lazy {
        VideoTransfers(
            Works(File(context.noBackupFilesDir, "videos")), look = { page, wanted, address -> video.plan(page, wanted, address) }, ready = { video.take(it) },
            alive = { db.downloads().unfinishedIds().toSet() }, able = { videoTools.able == Tools.Able.YES },
        )
    }

    /**
     * Looks for a newer page reader, when the last look is [since] ago (sites change, and it with
     * them): with Settings' "Look for updates" only, and only once videos are used. Whether one
     * is in place now.
     */
    private suspend fun lookForReader(since: Long): Boolean {
        if (!settings.flow.value.checkUpdates || !network.state.value.connected) return false
        val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        if (now - prefs.getLong("reader", 0) in 0 until since) return false
        prefs.edit().putLong("reader", now).apply()
        return readerUpdates.look() != null
    }

    val uploads: ke.co.kavangi.dannex.transfer.Uploads by lazy {
        ke.co.kavangi.dannex.transfer.Uploads(
            context, db.uploads(), { computers }, keepAlive,
            onDone = { u, to -> if (settings.flow.value.notifications) notices.uploaded(u.id, u.name, to, u.savedIn) },
            scope = scope,
            onStarted = { u, to -> if (settings.flow.value.notifications) notices.uploading(u.id, u.name, to) },
            onStopped = { u, to, why -> if (settings.flow.value.notifications) notices.uploadStopped(u.id, u.name, to, why) },
        )
    }

    val torrents: TorrentEngine by lazy {
        TorrentEngine(context, db.torrents(), storage, settings.flow, network.state, notices, keepAlive, scope) {
            settings.loaded()
            restarted.waits(settings.flow.value)
        }
    }

    /** Settings → Browser. */
    val browserSettings: BrowserSettingsStore by lazy { BrowserSettingsStore(context, scope) }

    /** The browser: its tabs and what they hold, bookmarks, history, the shield (browser/). Made when first opened. */
    val browser: Browser by lazy {
        val http = { client.base }
        val shield = Shield(context, http, scope) { at -> browserSettings.update { it.copy(listsAt = at) } }
        Browser(context, scope, browserSettings, BrowserDb.open(context), shield, http, { network.state.value.connected }, { network.state.value.unmetered }) { since, sitesToo ->
            video.forget(since)
            if (sitesToo) clearVideoCookies()
        }
    }

    /** What the browser saves goes to the downloads; a file a page made itself is told of like any finished one. */
    val saves: Saves by lazy {
        Saves(downloads, storage, db.downloads(), { settings.flow.value }) { id, name, uri, savedIn ->
            if (settings.flow.value.notifications) notices.done(id, name, null, uri, savedIn)
        }
    }

    /** Whether one of the app's screens shows (the process's lifecycle, DdmApp). */
    @Volatile
    var onScreen = false

    /** The app's own updates: found and fetched by themselves, installed with a tap
     *  (core/SelfUpdate.kt). Fetched while the app is away: a notification says it is ready. */
    val selfUpdate: SelfUpdate by lazy {
        SelfUpdate(context, scope, { network.state.value.unmetered }) { u ->
            if (!onScreen) notices.updateReady(u.version, SelfUpdate.installIntent(context))
        }
    }

    /** Looks for a newer version at most once a day while the app is used, when the person
     *  allows it (the background's daily look: SelfUpdate.schedule). */
    fun lookForUpdate(force: Boolean = false) {
        if (!settings.flow.value.checkUpdates && !force) return
        val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        if (!force && now - prefs.getLong("last", 0) < 24 * 3600_000L) return
        prefs.edit().putLong("last", now).apply()
        scope.launch { ke.co.kavangi.dannex.core.Updates.let { it.check(it.source(context)) }?.let(selfUpdate::found) }
    }

}

class DdmApp : Application() {
    lateinit var graph: Graph
        private set

    private val words = ke.co.kavangi.dannex.core.AppLanguage.Words()

    /** The notifications' and the widget's texts, in the language and with the digits of the screens. */
    override fun getResources(): android.content.res.Resources = words.of(baseContext, super.getResources())

    override fun onCreate() {
        super.onCreate()
        graph = Graph(this)
        val g = graph
        // Android 11 and later remember that an app crashed; before, the app writes it down itself.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            val next = Thread.getDefaultUncaughtExceptionHandler()
            Thread.setDefaultUncaughtExceptionHandler { t, e ->
                runCatching { g.lastStop.crashing() }
                next?.uncaughtException(t, e)
            }
        }
        // Before anything looks at a page: what a look Android ended in the middle left.
        g.scope.launch(Dispatchers.IO) { g.clearVideoCookies() }
        // What pages gave and nobody saved before the app was stopped, whether the browser opens or not.
        g.scope.launch(Dispatchers.IO) { MadeFile.folder(cacheDir).deleteRecursively() }
        // The lists start at once: downloads take up where they were, torrents too.
        g.downloads.poke()
        g.uploads.poke()
        g.torrents
        g.computers
        g.scope.launch {
            g.computers.list.map { it.isNotEmpty() }.distinctUntilChanged().collect {
                TransfersWorker.scheduleSentCheck(this@DdmApp, it)
            }
        }
        // The widget says what is next, or paused, while nothing runs (the transfers' service
        // updates it twice a second while something does).
        g.scope.launch { Upcoming.of(g).collect { ActiveWidget.update(this@DdmApp) } }
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) {
                g.onScreen = true
                // What was held back in the background goes on at once, its service in front again.
                TransfersWorker.shown(g)
                g.downloads.poke()
                g.uploads.poke()
                g.computers.setPace(Computers.Pace.FOREGROUND)
                g.lookForUpdate()
            }

            override fun onStop(owner: LifecycleOwner) {
                g.onScreen = false
                TransfersWorker.letInForAMoment()
                g.computers.setPace(Computers.Pace.BACKGROUND)
                g.torrents.flush()
            }
        })
        // Sound and Vibration change the notification channels (made again under their ids).
        g.scope.launch {
            g.settings.flow.map { it.notifySound to it.notifyVibrate }.distinctUntilChanged().collect { g.notices.createChannels() }
        }
        // The daily look in the background, while the person allows it.
        g.scope.launch {
            g.settings.flow.map { it.checkUpdates }.distinctUntilChanged().collect { SelfUpdate.schedule(this@DdmApp, it) }
        }
    }
}

val Context.graph: Graph get() = (applicationContext as DdmApp).graph
