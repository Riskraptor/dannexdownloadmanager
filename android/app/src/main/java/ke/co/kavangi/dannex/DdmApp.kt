package ke.co.kavangi.dannex

import android.app.Application
import android.content.Context
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import ke.co.kavangi.dannex.core.NetworkMonitor
import ke.co.kavangi.dannex.core.SelfUpdate
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.SettingsStore
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.downloads.Notices
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.TransfersWorker
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Discovery
import ke.co.kavangi.dannex.remote.Outbox
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.TokenVault
import ke.co.kavangi.dannex.torrent.TorrentEngine
import ke.co.kavangi.dannex.torrent.TorrentPhase
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import java.io.File

/** Everything the app is made of, made once per process. */
class Graph(val context: Context) {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    val db = Db.open(context)
    val settings = SettingsStore(context, scope)
    val network = NetworkMonitor(context)
    val notices = Notices(context).apply { createChannels() }
    val storage = Storage(context)
    val client = RemoteClient()
    val vault = TokenVault()
    val discovery = Discovery(context, scope)
    val outbox = Outbox(File(context.filesDir, "outbox.json"))

    private val keepAlive: () -> Unit = {
        val s = settings.flow.value
        TransfersWorker.keepAlive(context, s.wifiOnly && !s.torrentMobileData)
    }

    val computers: Computers by lazy {
        Computers(
            db.computers(), client, vault, discovery, network.state, outbox, scope,
            onSent = { c, t, sent -> downloads.receive(c, t, sent) },
            tunnelPort = { node -> ke.co.kavangi.dannex.remote.Tunnel.portFor(context, node) },
            myNode = { ke.co.kavangi.dannex.remote.Tunnel.ensureStarted(context) },
            tunnelWay = { node -> ke.co.kavangi.dannex.remote.Tunnel.way(node) },
            onOutbox = { c, t, items -> downloads.receiveOutbox(c, t, items) },
        )
    }

    val downloads: Downloads by lazy {
        Downloads(
            context, db.downloads(), storage, settings.flow, network.state, network.batterySaver, notices,
            { computers }, keepAlive, scope,
        )
    }

    val uploads: ke.co.kavangi.dannex.transfer.Uploads by lazy {
        ke.co.kavangi.dannex.transfer.Uploads(
            context, db.uploads(), { computers }, keepAlive,
            onDone = { u, to -> if (settings.flow.value.notifications) notices.uploaded(u.id, u.name, to, u.savedIn) },
            scope = scope,
        )
    }

    val torrents: TorrentEngine by lazy {
        TorrentEngine(context, db.torrents(), storage, settings.flow, network.state, notices, keepAlive, scope)
    }

    /** Whether one of the app's screens shows (the process's lifecycle, DdmApp). */
    @Volatile
    var onScreen = false

    /** The app on screen, a transfer running or a torrent playing: an update waits for it. */
    fun busy(): Boolean = onScreen ||
        downloads.items.value.any { it.state == DownloadState.RUNNING } ||
        uploads.items.value.any { it.state == DownloadState.RUNNING } ||
        torrents.torrents.value.any { it.streaming != null || it.phase in BUSY_PHASES }

    /** The app's own updates: found, fetched, installed by themselves (core/SelfUpdate.kt). */
    val selfUpdate: SelfUpdate by lazy { SelfUpdate(context, scope, { network.state.value.unmetered }, ::busy) }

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

    private companion object {
        val BUSY_PHASES = setOf(TorrentPhase.METADATA, TorrentPhase.CHECKING, TorrentPhase.DOWNLOADING)
    }
}

class DdmApp : Application() {
    lateinit var graph: Graph
        private set

    override fun onCreate() {
        super.onCreate()
        graph = Graph(this)
        val g = graph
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
                g.computers.setPace(Computers.Pace.FOREGROUND)
                g.lookForUpdate()
            }

            override fun onStop(owner: LifecycleOwner) {
                g.onScreen = false
                g.computers.setPace(Computers.Pace.BACKGROUND)
                g.torrents.flush()
                // An update fetched while the app was in use installs as it leaves, if nothing runs.
                (g.selfUpdate.state.value as? SelfUpdate.State.Ready)?.let { r ->
                    if (!g.busy()) g.scope.launch { g.selfUpdate.fetched(r.update)?.let { g.selfUpdate.install(it, r.update.version) } }
                }
            }
        })
        // The daily look in the background, while the person allows it.
        g.scope.launch {
            g.settings.flow.map { it.checkUpdates }.distinctUntilChanged().collect { SelfUpdate.schedule(this@DdmApp, it) }
        }
    }
}

val Context.graph: Graph get() = (applicationContext as DdmApp).graph
