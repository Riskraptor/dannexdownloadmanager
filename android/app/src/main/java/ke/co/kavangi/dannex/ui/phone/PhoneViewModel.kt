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
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

/** One line of the Phone list: a download or a torrent. */
sealed interface Entry {
    val key: String
    val addedAt: Long

    /** Its name as the list shows it. */
    val title: String get() = when (this) {
        is Download -> d.fileName
        is Torrent -> t.name
    }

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

/**
 * A row swiped away: off the list at once, removed for good when its Undo's time is over ([job]
 * null once that is asked, until the row has left the lists). It was paused meanwhile if it ran.
 */
private data class Leaving(val entry: Entry, val wasRunning: Boolean, val job: Job?)

/** How long a row swiped away can still come back (a little longer than its message shows). */
internal const val UNDO_MS = 6_500L

class PhoneViewModel(private val g: Graph) : ViewModel() {
    val filter = MutableStateFlow(Filter.ALL)
    val selected = MutableStateFlow<Set<String>>(emptySet())

    /**
     * While rows are ticked, the list keeps its rows and their order: a download that finishes
     * under Active, one that arrives, stays or waits, so no row slides from under the finger.
     * Rows the person removes leave; the rest comes back when the selection closes.
     */
    private val frozen = MutableStateFlow<Frozen?>(null)

    private val leaving = MutableStateFlow<Map<String, Leaving>>(emptyMap())

    val ui: StateFlow<PhoneUi> = combine(
        g.downloads.read, g.downloads.live, combine(g.torrents.torrents, g.torrents.listed) { t, l -> t to l },
        combine(filter, frozen, leaving) { f, z, l -> Triple(f, z, l) },
        combine(g.network.state, g.network.batterySaver, g.settings.flow) { n, saver, s -> Triple(n, saver, s) },
    ) { read, live, (torrents, listed), (f, fz, gone), (net, saver, s) ->
        val items = read.orEmpty()
        val every: List<Entry> = (items.map { Entry.Download(it, live[it.id]) } + torrents.map { Entry.Torrent(it) })
            .sortedByDescending { it.addedAt }
        // Rows swiped away stay out; once removed and gone from the lists, they are forgotten.
        val present = every.mapTo(HashSet()) { it.key }
        gone.filter { (k, l) -> l.job == null && k !in present }.keys.takeIf { it.isNotEmpty() }?.let { done -> leaving.update { it - done } }
        val all = every.filter { it.key !in gone }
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

    /** What a row's own button does: pause what runs or waits; resume (save, retry) what doesn't. */
    fun toggleRun(e: Entry) {
        when (e) {
            is Entry.Download -> if (e.d.state == DownloadState.PAUSED || e.d.state == DownloadState.ERROR) resume(e) else pause(e)
            is Entry.Torrent -> if (e.t.phase == TorrentPhase.PAUSED || e.t.phase == TorrentPhase.ERROR) resume(e) else pause(e)
        }
    }

    fun remove(e: Entry, deleteFile: Boolean) = when (e) {
        is Entry.Download -> g.downloads.remove(e.d.id, deleteFile)
        is Entry.Torrent -> g.torrents.remove(e.t.hash, deleteFile)
    }

    /**
     * [e] swiped away: off the list now (paused if it ran), removed for good (its file kept) after
     * [UNDO_MS] unless [undoSwipe] brings it back. One Undo at a time: a row swiped away before
     * goes for good now.
     */
    fun swipeAway(e: Entry) {
        leaving.value.filterValues { it.job != null }.keys.forEach(::settle)
        val ran = when (e) {
            is Entry.Download -> e.d.state == DownloadState.RUNNING || e.d.state == DownloadState.QUEUED || e.d.state == DownloadState.WAITING
            is Entry.Torrent -> e.t.active && !e.finished
        }
        if (ran) pause(e)
        val job = viewModelScope.launch {
            delay(UNDO_MS)
            settle(e.key)
        }
        leaving.update { it + (e.key to Leaving(e, ran, job)) }
    }

    /** Bring back the row swiped away as [key], as it was (running again if it ran). */
    fun undoSwipe(key: String) {
        val l = leaving.value[key]?.takeIf { it.job != null } ?: return
        l.job?.cancel()
        leaving.update { it - key }
        if (l.wasRunning) resume(l.entry)
    }

    /** Remove the row swiped away as [key] for good (it stays hidden until it has left the lists). */
    private fun settle(key: String) {
        val l = leaving.value[key]?.takeIf { it.job != null } ?: return
        l.job?.cancel()
        leaving.update { it + (key to l.copy(job = null)) }
        remove(l.entry, deleteFile = false)
    }

    /** Leaving the screen ends the Undo: what was swiped away goes now. */
    override fun onCleared() {
        leaving.value.filterValues { it.job != null }.keys.forEach(::settle)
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

    /** Whether the videos on the page at [url] can be looked for on this phone. */
    fun looksAt(url: String): Boolean = g.video.canLook(url)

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

    /** Finished download [d]'s file moved into the folder [tree]; [done] hears why not (null: it moved). */
    fun move(d: DownloadEntity, tree: String, done: (ke.co.kavangi.dannex.downloads.Storage.NotMoved?) -> Unit) = viewModelScope.launch {
        done(g.downloads.move(d.id, tree))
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
