package ke.co.kavangi.dannex

import android.app.Application
import android.content.Context
import android.os.Build
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.BrowserDb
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
import ke.co.kavangi.dannex.data.SettingsStore
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Notices
import ke.co.kavangi.dannex.downloads.Restarted
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.TransfersWorker
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Discovery
import ke.co.kavangi.dannex.remote.Outbox
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.TokenVault
import ke.co.kavangi.dannex.torrent.TorrentEngine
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
            onPostSent = { c, share, look -> postLooks.follow(c.caSha256, c.name, look, share) },
            book = ke.co.kavangi.dannex.remote.ReachBook(File(context.filesDir, "reach.json")),
        )
    }

    /** Posts shared to a computer, followed until it says what it found in them; one that ends
     *  while the share sheet isn't showing it is said in a notification. */
    val postLooks: ke.co.kavangi.dannex.remote.PostLooks by lazy {
        ke.co.kavangi.dannex.remote.PostLooks(
            scope,
            ask = { c, look -> computers.postLook(c, look) },
            told = computers.postAnswers,
            onEnded = { f -> if (settings.flow.value.notifications) notices.postLooked(f) },
            // A Try again's "looking" notification goes with it.
            onDropped = { f -> notices.cancelPost(f.link) },
        )
    }

    val downloads: Downloads by lazy {
        Downloads(
            context, db.downloads(), db.taken(), storage, settings.flow, network.state, network.batterySaver, notices,
            { computers }, keepAlive, scope, network.charging, moves,
            beforeStart = {
                settings.loaded()
                if (restarted.waits(settings.flow.value)) db.downloads().runnable().forEach { db.downloads().setState(it.id, DownloadState.PAUSED) }
            },
        )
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
        Browser(context, scope, browserSettings, BrowserDb.open(context), shield, http, { network.state.value.connected }, { network.state.value.unmetered })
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
