package ke.co.kavangi.dannex.ui.phone

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.torrent.TorrentView
import ke.co.kavangi.dannex.ui.launchIo
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import java.io.File

/** One line of the Phone list: a download or a torrent. */
sealed interface Entry {
    val key: String
    val addedAt: Long

    data class Download(val d: DownloadEntity, val live: Live?) : Entry {
        override val key get() = "d${d.id}"
        override val addedAt get() = d.addedAt
        val running get() = d.state == DownloadState.RUNNING
        val finished get() = d.state == DownloadState.DONE
    }

    data class Torrent(val t: TorrentView) : Entry {
        override val key get() = "t${t.hash}"
        override val addedAt get() = t.addedAt
        val finished get() = t.phase == TorrentPhase.COMPLETE || t.phase == TorrentPhase.SEEDING
    }
}

/** The Phone list's filters: by state, then by kind of file (as the desktop's categories). */
enum class Filter { ALL, ACTIVE, DONE, TORRENTS, VIDEOS, MUSIC, APPS, DOCUMENTS }

data class PhoneUi(
    /** The kinds of files in the list (their filters are offered when there are some). */
    val kinds: Set<MediaKinds.Kind> = emptySet(),
    val entries: List<Entry> = emptyList(),
    val all: Int = 0,
    val speed: Long = 0,
    val running: Int = 0,
    val waitingForWifi: Boolean = false,
    /** Downloads wait for the schedule's start (minutes of the day), or null. */
    val waitingForSchedule: Int? = null,
    val batterySaver: Boolean = false,
    val filter: Filter = Filter.ALL,
    /** What the unfinished files of known size hold, and have of it (the Now panel's comet). */
    val activeDone: Long = 0,
    val activeSize: Long = 0,
    /** Unfinished downloads and torrents (running, waiting, paused or failed). */
    val unfinished: Int = 0,
    /**
     * The downloads and the torrents were read (false only in the app's first moments): before,
     * an empty list means "not read yet" and the screen shows its rows' shapes, never "Nothing
     * downloading" for a moment.
     */
    val loaded: Boolean = true,
)

private fun kindOf(e: Entry): MediaKinds.Kind? = when (e) {
    is Entry.Download -> MediaKinds.kind(e.d.fileName)
    is Entry.Torrent -> null
}

/** The list's rows, in order, as they were when a selection began (and the filter they were under). */
private data class Frozen(val filter: Filter, val keys: List<String>)

class PhoneViewModel(private val g: Graph) : ViewModel() {
    val filter = MutableStateFlow(Filter.ALL)
    val selected = MutableStateFlow<Set<String>>(emptySet())

    /**
     * While rows are ticked, the list keeps its rows and their order: a download that finishes
     * under Active, one that arrives, stays or waits, so no row slides from under the finger.
     * Rows the person removes leave; the rest comes back when the selection closes.
     */
    private val frozen = MutableStateFlow<Frozen?>(null)

    val ui: StateFlow<PhoneUi> = combine(
        g.downloads.read, g.downloads.live, combine(g.torrents.torrents, g.torrents.listed) { t, l -> t to l },
        combine(filter, frozen) { f, z -> f to z },
        combine(g.network.state, g.network.batterySaver, g.settings.flow) { n, saver, s -> Triple(n, saver, s) },
    ) { read, live, (torrents, listed), (f, fz), (net, saver, s) ->
        val items = read.orEmpty()
        val all: List<Entry> = (items.map { Entry.Download(it, live[it.id]) } + torrents.map { Entry.Torrent(it) })
            .sortedByDescending { it.addedAt }
        val shown = all.filter { e ->
            when (f) {
                Filter.ALL -> true
                Filter.ACTIVE -> when (e) {
                    is Entry.Download -> !e.finished
                    is Entry.Torrent -> !e.finished
                }
                Filter.DONE -> when (e) {
                    is Entry.Download -> e.finished
                    is Entry.Torrent -> e.finished
                }
                Filter.TORRENTS -> e is Entry.Torrent
                Filter.VIDEOS -> kindOf(e) == MediaKinds.Kind.VIDEO
                Filter.MUSIC -> kindOf(e) == MediaKinds.Kind.AUDIO
                Filter.APPS -> kindOf(e) == MediaKinds.Kind.APP
                Filter.DOCUMENTS -> kindOf(e).let { it == MediaKinds.Kind.DOCUMENT || it == MediaKinds.Kind.ARCHIVE || it == MediaKinds.Kind.IMAGE }
            }
        }
        val entries = when {
            fz == null -> shown
            // The filter changed while selecting: the new filter's rows, held from now.
            fz.filter != f -> shown.also { s2 -> frozen.value = Frozen(f, s2.map { it.key }) }
            else -> all.associateBy { it.key }.let { byKey -> fz.keys.mapNotNull { byKey[it] } }
        }
        val waiting = items.any { it.state == DownloadState.WAITING } && s.wifiOnly && net.connected && !net.unmetered
        val open = all.filter { e -> (e as? Entry.Download)?.finished == false || (e as? Entry.Torrent)?.finished == false }
        var activeDone = 0L
        var activeSize = 0L
        open.forEach { e ->
            when (e) {
                is Entry.Download -> {
                    val size = if (e.d.size > 0) e.d.size else e.live?.size ?: -1
                    if (size > 0) {
                        activeSize += size
                        activeDone += (e.live?.done ?: e.d.done).coerceAtMost(size)
                    }
                }
                is Entry.Torrent -> if (e.t.size > 0) {
                    activeSize += e.t.size
                    activeDone += e.t.done.coerceAtMost(e.t.size)
                }
            }
        }
        PhoneUi(
            activeDone = activeDone,
            activeSize = activeSize,
            unfinished = open.size,
            kinds = all.mapNotNull { e -> (e as? Entry.Download)?.let { kindOf(it) } }.toSet(),
            entries = entries,
            all = all.size,
            speed = live.values.sumOf { it.speed } + torrents.sumOf { it.downSpeed },
            running = items.count { it.state == DownloadState.RUNNING } + torrents.count { it.active && it.phase != TorrentPhase.SEEDING },
            waitingForWifi = waiting && g.downloads.inSchedule(),
            waitingForSchedule = s.scheduleStart.takeIf {
                s.scheduleOn && !g.downloads.inSchedule() && items.any { it.computerId == null && it.state in setOf(DownloadState.WAITING, DownloadState.QUEUED) }
            },
            // Running or about to (a queue between two files doesn't make it come and go).
            batterySaver = saver && items.any { it.state == DownloadState.RUNNING || it.state == DownloadState.QUEUED },
            filter = f,
            loaded = read != null && listed,
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), PhoneUi(loaded = false))

    fun toggle(key: String) {
        if (selected.value.isEmpty()) frozen.value = Frozen(filter.value, ui.value.entries.map { it.key })
        selected.value = selected.value.let { if (key in it) it - key else it + key }
        if (selected.value.isEmpty()) frozen.value = null
    }

    fun clearSelection() {
        selected.value = emptySet()
        frozen.value = null
    }

    fun pause(e: Entry) = when (e) {
        is Entry.Download -> g.downloads.pause(e.d.id)
        is Entry.Torrent -> g.torrents.pause(e.t.hash)
    }

    fun resume(e: Entry) = when (e) {
        is Entry.Download -> g.downloads.resume(e.d.id)
        is Entry.Torrent -> g.torrents.resume(e.t.hash)
    }

    fun remove(e: Entry, deleteFile: Boolean) = when (e) {
        is Entry.Download -> g.downloads.remove(e.d.id, deleteFile)
        is Entry.Torrent -> g.torrents.remove(e.t.hash, deleteFile)
    }

    fun forSelection(f: (Entry) -> Unit) {
        val keys = selected.value
        ui.value.entries.filter { it.key in keys }.forEach(f)
        clearSelection()
    }

    fun startDespiteSchedule() = g.downloads.startDespiteSchedule()
    fun pauseAll() = g.downloads.pauseAll()
    fun resumeAll() = g.downloads.resumeAll()
    fun clearFinished() = g.downloads.clearFinished()

    /** Use mobile data for the downloads waiting for Wi-Fi (turns Wi-Fi only off). */
    fun allowMobileData() = viewModelScope.launchIo { g.settings.setWifiOnly(false) }

    fun problemText(code: String?) = g.downloads.problemText(ke.co.kavangi.dannex.downloads.Problem.of(code))

    /** Open a finished download: the player for sound and video, the installer for an app, else the phone's viewer. */
    fun open(context: Context, d: DownloadEntity) {
        val uri = d.contentUri?.let(Uri::parse) ?: File(d.dir, d.fileName).takeIf { it.exists() }?.let(g.storage::contentUri) ?: return
        val name = d.fileName
        if (MediaKinds.isPlayable(name)) {
            PlayerActivity.play(context, uri, name, folder = d.dir)
            return
        }
        val view = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, MediaKinds.mimeOf(name))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            clipData = ClipData.newRawUri(name, uri)
        }
        // The app Android opens this kind of file with; the choice of apps when there is none yet.
        runCatching { context.startActivity(view) }
            .recoverCatching { context.startActivity(Intent.createChooser(view, context.getString(R.string.action_open_with))) }
    }

    /** A .torrent downloaded here: its torrent added on this phone, and its page opened. */
    fun addTorrent(context: Context, d: DownloadEntity) = viewModelScope.launchIo {
        val bytes = runCatching {
            val uri = d.contentUri?.let(Uri::parse)
            if (uri != null) context.contentResolver.openInputStream(uri)?.use { it.readBytes() } else File(d.dir, d.fileName).readBytes()
        }.getOrNull() ?: return@launchIo
        val meta = g.torrents.inspect(bytes) ?: return@launchIo
        val hash = g.torrents.add(meta)
        context.startActivity(
            Intent(context, ke.co.kavangi.dannex.MainActivity::class.java)
                .setAction(ke.co.kavangi.dannex.MainActivity.ACTION_SHOW)
                .putExtra(ke.co.kavangi.dannex.MainActivity.EXTRA_TORRENT, hash)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        )
    }

    fun share(context: Context, d: DownloadEntity) {
        val uri = d.contentUri?.let(Uri::parse) ?: return
        val send = Intent(Intent.ACTION_SEND).apply {
            type = MediaKinds.mimeOf(d.fileName)
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            clipData = ClipData.newRawUri(d.fileName, uri)
        }
        runCatching { context.startActivity(Intent.createChooser(send, context.getString(R.string.action_share))) }
    }

    fun copyLink(context: Context, url: String) {
        val cm = context.getSystemService(android.content.ClipboardManager::class.java)
        cm?.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.clip_link), url))
    }
}
