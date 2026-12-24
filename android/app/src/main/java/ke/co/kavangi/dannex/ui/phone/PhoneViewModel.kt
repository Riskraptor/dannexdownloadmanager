package ke.co.kavangi.dannex.ui.phone

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.os.StatFs
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Checksums
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Look
import ke.co.kavangi.dannex.downloads.Looks
import ke.co.kavangi.dannex.downloads.NotRenamed
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.again
import ke.co.kavangi.dannex.downloads.checksums
import ke.co.kavangi.dannex.downloads.move
import ke.co.kavangi.dannex.downloads.problemText
import ke.co.kavangi.dannex.downloads.rename
import ke.co.kavangi.dannex.downloads.renewAddress
import ke.co.kavangi.dannex.downloads.setQueue
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.torrent.TorrentView
import ke.co.kavangi.dannex.ui.launchIo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.text.Collator

/** The list's rows, in order, as they were when a selection began (and what was shown then). */
private data class Frozen(val shown: Shown, val keys: List<String>)

/** Which rows are asked for: a chip, a search. */
private data class Shown(val filter: Filter = Filter.ALL, val query: String = "")

/**
 * A torrent taken off the list: hidden at once (and paused meanwhile if it ran), removed for
 * good when its Undo's time is over ([job] null once that is asked, until the row has left the
 * lists). Downloads have this in the database (`Downloads.removeSoon`).
 */
private data class Leaving(val torrent: TorrentView, val ran: Boolean, val deleteFile: Boolean, val job: Job?)

/** What the list is made of besides the rows themselves. */
private data class Around(val wifiOnlyHolds: Boolean, val saver: Boolean, val sort: ListSort, val reversed: Boolean, val free: Long)

@OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
class PhoneViewModel(private val g: Graph) : ViewModel() {
    private val shown = MutableStateFlow(Shown())
    val selected = MutableStateFlow<Set<String>>(emptySet())

    /**
     * While rows are ticked, the list keeps its rows and their order: a download that finishes
     * under Unfinished, one that arrives, stays or waits, so no row slides from under the finger.
     * Rows the person removes leave; the rest comes back when the selection closes.
     */
    private val frozen = MutableStateFlow<Frozen?>(null)

    private val leaving = MutableStateFlow<Map<String, Leaving>>(emptyMap())

    private val names = Collator.getInstance()

    /** The speeds the rows are ordered by, looked at every few seconds: rows don't trade places twice a second. */
    private val pace: Flow<Map<String, Long>> = g.settings.flow.map { it.listSort == ListSort.SPEED }.distinctUntilChanged().transformLatest { on ->
        if (!on) {
            emit(emptyMap())
            return@transformLatest
        }
        while (true) {
            emit(g.downloads.live.value.map { (id, l) -> "d$id" to l.speed }.toMap() + g.torrents.torrents.value.associate { "t${it.hash}" to it.downSpeed })
            delay(PACE_MS)
        }
    }

    private val free: Flow<Long> = flow {
        while (true) {
            emit(runCatching { StatFs(Environment.getExternalStorageDirectory().path).availableBytes }.getOrDefault(-1))
            delay(SPACE_MS)
        }
    }.flowOn(Dispatchers.IO).distinctUntilChanged()

    private val rows: Flow<Pair<List<Entry>, Boolean>> = combine(
        g.downloads.read, g.downloads.live, g.torrents.torrents, g.torrents.listed,
    ) { read, live, torrents, listed ->
        (read.orEmpty().map { Entry.Download(it, live[it.id]) } + torrents.map { Entry.Torrent(it) }) to (read != null && listed)
    }

    private val around: Flow<Around> = combine(g.network.state, g.network.batterySaver, g.settings.flow, free) { net, saver, s, room ->
        Around(s.wifiOnly && net.connected && !net.unmetered, saver, s.listSort, s.listReversed, room)
    }

    val ui: StateFlow<PhoneUi> = combine(
        rows, combine(shown, frozen, leaving) { s, z, l -> Triple(s, z, l) }, around, pace, g.queues.list,
    ) { (every, loaded), (want, held, gone), about, paces, _ ->
        // Torrents taken off stay out; once removed and gone from the lists, they are forgotten.
        val present = every.mapTo(HashSet()) { it.key }
        gone.filter { (k, l) -> l.job == null && k !in present }.keys.takeIf { it.isNotEmpty() }?.let { done -> leaving.update { it - done } }
        val all = every.filter { it.key !in gone }
        val fits = { e: Entry -> want.filter.takes(e) && matches(e, want.query) }
        val entries = if (held != null && held.shown == want) {
            all.associateBy { it.key }.let { byKey -> held.keys.mapNotNull { byKey[it] } }
        } else {
            inOrder(all.filter(fits), about.sort, about.reversed, paces, names).also { now ->
                // The chip changed while selecting: the new chip's rows, held from now.
                if (held != null) frozen.value = Frozen(want, now.map { it.key })
            }
        }
        val items = all.mapNotNull { (it as? Entry.Download)?.d }
        val totals = Totals.of(all)
        val next = g.queues.nextUp(items)
        PhoneUi(
            entries = entries,
            all = all.size,
            counts = counts(all, want.query),
            totals = totals,
            filter = want.filter,
            query = want.query,
            sort = about.sort,
            reversed = about.reversed,
            waitingForWifi = about.wifiOnlyHolds && items.any { it.error == Hold.WIFI.code },
            next = next,
            nextSize = if (next == null) 0 else items.filter { it.queueId == next.queue.id && it.state == DownloadState.WAITING }.sumOf { (it.size - it.done).coerceAtLeast(0) },
            lowSpace = lowSpace(about.free, totals.left),
            // Running or about to (a queue between two files doesn't make it come and go).
            batterySaver = about.saver && items.any { it.state == DownloadState.RUNNING || it.state == DownloadState.QUEUED },
            loaded = loaded,
        )
    }.flowOn(Dispatchers.Default).stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), PhoneUi(loaded = false))

    fun show(filter: Filter) = shown.update { it.copy(filter = filter) }

    fun search(words: String) = shown.update { it.copy(query = words) }

    fun order(sort: ListSort, reversed: Boolean) = viewModelScope.launchIo { g.settings.update { it.copy(listSort = sort, listReversed = reversed) } }

    fun toggle(key: String) {
        if (selected.value.isEmpty()) frozen.value = Frozen(shown.value, ui.value.entries.map { it.key })
        selected.value = selected.value.let { if (key in it) it - key else it + key }
        if (selected.value.isEmpty()) frozen.value = null
    }

    /** Tick every row shown; all ticked already: none. */
    fun toggleAll() {
        val keys = ui.value.entries.map { it.key }
        if (selected.value.size >= keys.size) clearSelection() else selected.value = keys.toSet()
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

    /**
     * [entries] off the list now, really gone (with [deleteFile], their files too) once the time
     * to undo it is over. Answers what brings them back as they were.
     */
    fun removeSoon(entries: List<Entry>, deleteFile: Boolean = false): () -> Unit {
        val downloads = entries.mapNotNull { (it as? Entry.Download)?.d?.id }
        val torrents = entries.mapNotNull { (it as? Entry.Torrent)?.t }
        if (downloads.isNotEmpty()) g.downloads.removeSoon(downloads, deleteFile)
        for (t in torrents) {
            val ran = t.active && t.phase != TorrentPhase.SEEDING
            if (ran) g.torrents.pause(t.hash)
            val key = "t${t.hash}"
            val job = viewModelScope.launch {
                delay(Downloads.UNDO_MS)
                settle(key)
            }
            leaving.update { it + (key to Leaving(t, ran, deleteFile, job)) }
        }
        return {
            if (downloads.isNotEmpty()) g.downloads.bringBack(downloads)
            torrents.forEach { bringBack("t${it.hash}") }
        }
    }

    private fun bringBack(key: String) {
        val l = leaving.value[key]?.takeIf { it.job != null } ?: return
        l.job?.cancel()
        leaving.update { it - key }
        if (l.ran) g.torrents.resume(l.torrent.hash)
    }

    /** The torrent taken off as [key] removed for good (it stays hidden until it has left the lists). */
    private fun settle(key: String) {
        val l = leaving.value[key]?.takeIf { it.job != null } ?: return
        leaving.update { it + (key to l.copy(job = null)) }
        l.job?.cancel()
        g.torrents.remove(l.torrent.hash, l.deleteFile)
    }

    /** Leaving the screen ends the torrents' Undo: what was taken off goes now. */
    override fun onCleared() {
        leaving.value.filterValues { it.job != null }.keys.forEach(::settle)
    }

    fun forSelection(f: (Entry) -> Unit) {
        val keys = selected.value
        ui.value.entries.filter { it.key in keys }.forEach(f)
        clearSelection()
    }

    /** Every finished row off the list (their files stay); null when there is none. Otherwise how many, and what undoes it. */
    fun clearFinished(): Pair<Int, () -> Unit>? {
        val ids = g.downloads.items.value.filter { it.state == DownloadState.DONE }.map { it.id }
        if (ids.isEmpty()) return null
        g.downloads.removeSoon(ids, deleteFile = false)
        return ids.size to { g.downloads.bringBack(ids) }
    }

    fun pauseAll() = g.scope.launch { g.pauseAll() }
    fun resumeAll() = g.scope.launch { g.resumeAll() }

    fun startQueue(q: QueueEntity) = g.scope.launch { g.queues.start(q.id) }

    /** [ids] into queue [queue] ([Queues.NONE]: in none). */
    fun toQueue(ids: List<Long>, queue: Long) = g.downloads.setQueue(ids, queue)

    /** [d] now: out of its queue, so it waits for nobody's hour. */
    fun now(d: DownloadEntity) = toQueue(listOf(d.id), Queues.NONE)

    /** [d] downloaded once more, beside the file there is. */
    fun again(d: DownloadEntity) = g.scope.launch { g.downloads.again(d) }

    /** Download [id] as it is now, with its transfer's figures: Read(null) once it has left the list; null until the list was read. */
    fun entry(id: Long): Flow<Read?> = combine(g.downloads.read, g.downloads.live) { read, live ->
        read?.let { all -> Read(all.firstOrNull { it.id == id }?.let { Entry.Download(it, live[id]) }) }
    }.distinctUntilChanged()

    data class Read(val e: Entry.Download?)

    /** Download [id]'s speeds over its last minute, the oldest first. */
    fun speeds(id: Long): List<Long> = g.downloads.speeds(id)

    private val _moving = MutableStateFlow<Set<Long>>(emptySet())

    /** Downloads whose file is on its way to another folder. */
    val moving: StateFlow<Set<Long>> = _moving

    /** Download [id]'s file into the folder [tree]; [done] is told null when it is there, else why not. */
    fun moveTo(id: Long, tree: String, done: (Storage.NotMoved?) -> Unit) = g.scope.launch {
        _moving.update { it + id }
        val why = g.downloads.move(id, tree)
        _moving.update { it - id }
        withContext(Dispatchers.Main) { done(why) }
    }

    /** [d]'s file named [name]; [done] is told null when it is, else why not. */
    fun rename(d: DownloadEntity, name: String, done: (NotRenamed?) -> Unit) = g.scope.launch {
        val why = g.downloads.rename(d.id, name)
        withContext(Dispatchers.Main) { done(why) }
    }

    fun renewAddress(d: DownloadEntity, address: String) = g.downloads.renewAddress(d.id, address)

    /** [d]'s file's checksums; [read] is told how many bytes were read; null: its file is gone. */
    suspend fun checksums(d: DownloadEntity, read: (Long) -> Unit): Checksums? = g.downloads.checksums(d, read)

    /** What was taken off the list, said on it with its Undo. */
    class Gone(val what: List<Entry>, val undo: () -> Unit)

    private val _gone = Channel<Gone>(Channel.BUFFERED)
    val gone: Flow<Gone> = _gone.receiveAsFlow()

    /** [entries] off the list with an Undo ([gone]), from wherever it was asked. */
    fun remove(entries: List<Entry>, deleteFile: Boolean) {
        _gone.trySend(Gone(entries, removeSoon(entries, deleteFile)))
    }

    /** Words for the list to show once ("5 downloads added"). */
    private val _said = Channel<String>(Channel.BUFFERED)
    val said: Flow<String> = _said.receiveAsFlow()

    private val looker by lazy { Looks(g.downloads.web, g.downloads.userAgent) }
    private val _looks = MutableStateFlow<Map<String, Look>>(emptyMap())

    /** What the servers said about the addresses to be added, as it comes in. */
    val looks: StateFlow<Map<String, Look>> = _looks

    /** Video pages among them: looked at by the phone, not asked of their servers. */
    private val pages by lazy { PageLooks(g.video) }

    fun firstLook(url: String): Look = if (pages.takes(url)) pages.first(url) else looker.first(url)

    /** Ask about each of [urls] not asked about yet. */
    fun look(urls: List<String>) {
        for (u in urls) {
            if (u in _looks.value) continue
            val page = pages.takes(u)
            _looks.update { it + (u to if (page) pages.first(u) else looker.first(u)) }
            viewModelScope.launch {
                val l = if (page) pages.look(u) else looker.look(u)
                _looks.update { it + (u to l) }
            }
        }
    }

    /** [urls] whose look failed for a while only (no network, a busy site): looked at once more. */
    fun lookAgain(urls: Collection<String>) {
        for (u in urls) {
            if (_looks.value[u]?.again != true) continue
            _looks.update { it + (u to pages.first(u)) }
            viewModelScope.launch {
                val l = pages.look(u)
                _looks.update { it + (u to l) }
            }
        }
    }

    /** Download every one of [urls], in their order, into queue [queue] and folder [tree]; what came of it is [said] on the list. */
    fun addSeveral(context: Context, urls: List<String>, queue: Long, tree: String?, done: () -> Unit) = g.scope.launch {
        var new = 0
        var there = 0
        for (u in urls) {
            if (Links.isMagnet(u)) {
                if (g.torrents.addMagnet(u) != null) new++
                continue
            }
            // Many at once are never asked about one by one: a name that is taken is numbered.
            val taken = g.settings.flow.value.duplicates.takeIf { it != Duplicates.ASK } ?: Duplicates.RENAME
            // A video's page: saved with the usual choice, as one tap on its sheet saves it.
            if (pages.takes(u)) {
                val added = pages.save(u, queue, tree, taken)
                new += added.count { it is Added.New }
                there += added.count { it !is Added.New }
                continue
            }
            if (g.downloads.add(u, queueId = queue, folderUri = tree, duplicates = taken) is Added.New) new++ else there++
        }
        val r = context.resources
        _said.trySend(
            listOfNotNull(
                r.getQuantityString(R.plurals.added_count, new, new).takeIf { new > 0 },
                r.getQuantityString(R.plurals.added_there, there, there).takeIf { there > 0 },
            ).joinToString(" "),
        )
        _looks.value = emptyMap()
        withContext(Dispatchers.Main) { done() }
    }

    /** Use mobile data for the downloads waiting for Wi-Fi (turns Wi-Fi only off). */
    fun allowMobileData() = viewModelScope.launchIo { g.settings.setWifiOnly(false) }

    /** Whether the videos on the page at [url] can be looked for on this phone. */
    fun looksAt(url: String): Boolean = g.video.canLook(url)

    fun problemText(code: String?) = g.downloads.problemText(Problem.of(code))

    /** Open a finished download: the player for sound and video, the installer for an app, else the phone's viewer. */
    fun open(context: Context, d: DownloadEntity) {
        if (MediaKinds.isApk(d.fileName)) {
            install(context, d.contentUri)
            return
        }
        // A .torrent file: added to the phone's torrents, not opened elsewhere.
        if (MediaKinds.kind(d.fileName) == MediaKinds.Kind.TORRENT) {
            addTorrent(context, d)
            return
        }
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
    private fun addTorrent(context: Context, d: DownloadEntity) = viewModelScope.launchIo {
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

    /** The finished files [all] to another app, in one go. */
    fun share(context: Context, all: List<DownloadEntity>) {
        val uris = all.mapNotNull { it.contentUri?.let(Uri::parse) }
        if (uris.isEmpty()) return
        val types = all.map { MediaKinds.mimeOf(it.fileName) }.distinct()
        val send = Intent(if (uris.size == 1) Intent.ACTION_SEND else Intent.ACTION_SEND_MULTIPLE).apply {
            type = types.singleOrNull() ?: types.map { it.substringBefore('/') }.distinct().singleOrNull()?.let { "$it/*" } ?: "*/*"
            if (uris.size == 1) putExtra(Intent.EXTRA_STREAM, uris[0]) else putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            clipData = ClipData.newRawUri(all[0].fileName, uris[0]).also { c -> uris.drop(1).forEach { c.addItem(ClipData.Item(it)) } }
        }
        runCatching { context.startActivity(Intent.createChooser(send, context.getString(R.string.action_share))) }
    }

    fun copyLink(context: Context, url: String) = copyText(context, url)

    companion object {
        private const val PACE_MS = 5_000L
        private const val SPACE_MS = 20_000L
    }
}

/** [text] on the phone's clipboard. */
internal fun copyText(context: Context, text: String) {
    val cm = context.getSystemService(android.content.ClipboardManager::class.java)
    cm?.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.clip_link), text))
}
