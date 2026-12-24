package ke.co.kavangi.dannex.torrent

import android.content.Context
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.TorrentDao
import ke.co.kavangi.dannex.data.TorrentEntity
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Notices
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.TransfersWorker
import ke.co.kavangi.dannex.downloads.Upkeep
import ke.co.kavangi.dannex.naming.Links
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.libtorrent4j.AddTorrentParams
import org.libtorrent4j.AlertListener
import org.libtorrent4j.MoveFlags
import org.libtorrent4j.Priority
import org.libtorrent4j.SessionHandle
import org.libtorrent4j.SessionManager
import org.libtorrent4j.SessionParams
import org.libtorrent4j.SettingsPack
import org.libtorrent4j.Sha1Hash
import org.libtorrent4j.TorrentFlags
import org.libtorrent4j.TorrentHandle
import org.libtorrent4j.TorrentInfo
import org.libtorrent4j.TorrentStatus
import org.libtorrent4j.Vectors
import org.libtorrent4j.alerts.AddTorrentAlert
import org.libtorrent4j.alerts.Alert
import org.libtorrent4j.alerts.AlertType
import org.libtorrent4j.alerts.SaveResumeDataAlert
import org.libtorrent4j.alerts.StorageMovedAlert
import org.libtorrent4j.alerts.StorageMovedFailedAlert
import org.libtorrent4j.alerts.TorrentAlert
import org.libtorrent4j.alerts.TorrentErrorAlert
import org.libtorrent4j.swig.libtorrent
import org.libtorrent4j.swig.settings_pack
import org.libtorrent4j.swig.torrent_flags_t
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/**
 * Torrents on the phone, through libtorrent (libtorrent4j, MIT; libtorrent itself BSD-3-Clause).
 * Kept in the app's list with their metadata and resume data, so they take up where they were
 * after the app or the phone restarts; paused on mobile data unless allowed; stopped once
 * complete unless seeding is on; and a file played while it downloads gets its pieces first.
 */
class TorrentEngine(
    private val context: Context,
    private val dao: TorrentDao,
    private val storage: Storage,
    private val settings: StateFlow<Settings>,
    private val net: StateFlow<NetState>,
    private val notices: Notices,
    private val keepAlive: () -> Unit,
    private val scope: CoroutineScope,
    /** Before anything starts: the settings read; true when what ran before a restart waits, paused. */
    private val beforeStart: suspend () -> Boolean = { false },
) {
    private val _torrents = MutableStateFlow<List<TorrentView>>(emptyList())
    val torrents: StateFlow<List<TorrentView>> = _torrents.asStateFlow()

    /**
     * Whether [torrents] was made once (or there is none to make): before, an empty list means
     * "not read yet" (a screen shows its rows' shapes), never "no torrent".
     */
    private val _listed = MutableStateFlow(false)
    val listed: StateFlow<Boolean> = _listed.asStateFlow()

    /** Whether libtorrent's native library loaded and its session runs. */
    private val _ready = MutableStateFlow(false)
    val ready: StateFlow<Boolean> = _ready.asStateFlow()

    private var session: SessionManager? = null
    private val started = Mutex()
    private val records = ConcurrentHashMap<String, TorrentEntity>()
    private val errors = ConcurrentHashMap<String, String>()
    private val streams = ConcurrentHashMap<String, Int>()
    private val lastAhead = ConcurrentHashMap<String, Int>()
    private val askedMeta: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    private val tempDir by lazy { File(context.cacheDir, "torrents").apply { mkdirs() } }

    init {
        scope.launch(Dispatchers.IO) {
            val waits = beforeStart()
            dao.all().forEach {
                // After a restart of the phone, when Settings says so: paused until resumed.
                val paused = it.paused || (waits && it.finishedAt == null)
                if (paused != it.paused) dao.setPaused(it.infoHash, true)
                records[it.infoHash] = it.copy(paused = paused)
            }
            // None, or libtorrent couldn't start: nothing will be listed, and nothing is coming.
            if (records.isEmpty() || ensureSession() == null) _listed.value = true
            while (true) {
                if (session != null) {
                    refresh()
                    _listed.value = true
                }
                delay(1_000)
            }
        }
        scope.launch {
            settings.map {
                listOf(
                    it.torrentMobileData, it.torrentUploadLimit, it.torrentDownloadLimit, it.torrentSeed, it.seedRatio,
                    it.seedMinutes, it.seedOnMobile, it.torrentPort, it.torrentEncryption, it.torrentDht, it.torrentSequential,
                )
            }.distinctUntilChanged().collect { applyNetwork() }
        }
        scope.launch { net.map { it.cellular to it.unmetered }.distinctUntilChanged().collect { applyNetwork() } }
        // Another network: its peers are called over it at once, instead of the old network's
        // connections timing out first (newer Androids don't tell libtorrent of the change).
        scope.launch {
            net.map { it.route }.filterNotNull().distinctUntilChanged().drop(1).collect { runCatching { session?.reopenNetworkSockets() } }
        }
        // Every half minute, what changed is written down (which pieces are here).
        scope.launch(Dispatchers.IO) {
            while (true) {
                delay(30_000)
                saveAll()
            }
        }
    }

    /** Mobile data not allowed and the phone on it: torrents wait. */
    private fun waitingForWifi(): Boolean {
        val n = net.value
        return n.connected && !n.unmetered && n.cellular && !settings.value.torrentMobileData
    }

    /** Whether a torrent runs: none does without a network, nor on mobile data it may not use. */
    fun busy(): Boolean = waitsFor().isEmpty() && _torrents.value.any { it.active }

    /** What the torrents that would run wait for. */
    fun waitsFor(): Set<Hold> = when {
        _torrents.value.none { it.active || it.phase == TorrentPhase.WAITING_WIFI } -> emptySet()
        waitingForWifi() -> setOf(Hold.WIFI)
        !net.value.connected -> setOf(Hold.NETWORK)
        else -> emptySet()
    }

    private suspend fun ensureSession(): SessionManager? = started.withLock {
        session?.let { return it }
        withContext(Dispatchers.IO) {
            runCatching {
                val sp = TorrentRules.pack(settings.value, SettingsPack().activeDownloads(4).activeSeeds(4).alertQueueSize(5000))
                sp.setString(settings_pack.string_types.user_agent.swigValue(), "DDM/Android")
                val m = SessionManager(false)
                m.addListener(listener)
                m.start(SessionParams(sp))
                session = m
                _ready.value = true
                applyNetwork()
                for (r in records.values) restore(m, r)
                m
            }.getOrElse {
                _ready.value = false
                null
            }
        }
    }

    private fun restore(m: SessionManager, r: TorrentEntity) {
        val dir = File(r.dir).apply { mkdirs() }
        val meta = r.metadata
        if (meta != null) {
            val resume = r.resumeData?.let { data -> File(tempDir, "${r.infoHash}.resume").apply { writeBytes(data) } }
            val ti = runCatching { TorrentInfo(meta) }.getOrNull() ?: return
            m.download(ti, dir, resume, priorities(r.wanted, ti.numFiles()), null, torrent_flags_t())
        } else if (r.magnet != null) {
            m.download(r.magnet, dir, torrent_flags_t())
        }
    }

    private fun priorities(wanted: String, count: Int): Array<Priority>? {
        if (wanted.isEmpty()) return null
        return Array(count) { i -> if (wanted.getOrNull(i) == '0') Priority.IGNORE else Priority.DEFAULT }
    }

    private val listener = object : AlertListener {
        override fun types(): IntArray = intArrayOf(
            AlertType.ADD_TORRENT.swig(), AlertType.TORRENT_FINISHED.swig(), AlertType.SAVE_RESUME_DATA.swig(),
            AlertType.TORRENT_ERROR.swig(), AlertType.METADATA_RECEIVED.swig(), AlertType.STORAGE_MOVED.swig(),
            AlertType.STORAGE_MOVED_FAILED.swig(),
        )

        override fun alert(alert: Alert<*>) {
            val handle = (alert as? TorrentAlert<*>)?.handle() ?: return
            val hash = runCatching { handle.infoHash().toHex() }.getOrNull() ?: return
            when (alert) {
                is AddTorrentAlert -> {
                    val r = records[hash] ?: return
                    // Ours to start and stop, not libtorrent's queue's.
                    handle.unsetFlags(TorrentFlags.AUTO_MANAGED)
                    if (settings.value.torrentSequential) handle.setFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD)
                    val st = runCatching { handle.status() }.getOrNull()
                    if (r.paused || (r.finishedAt != null && !seeds(r, st))) handle.pause() else handle.resume()
                    handle.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
                }
                is SaveResumeDataAlert -> {
                    val params = alert.params()
                    val data = runCatching { AddTorrentParams.writeResumeDataBuf(params) }.getOrNull() ?: return
                    // A magnet link's metadata, once it came: kept as a .torrent of its own.
                    val meta = if (records[hash]?.metadata == null) {
                        runCatching { Vectors.byte_vector2bytes(libtorrent.write_torrent_file(params.swig()).bencode()) }
                            .getOrNull()?.takeIf { it.isNotEmpty() && it[0] == 'd'.code.toByte() }
                    } else {
                        null
                    }
                    scope.launch(Dispatchers.IO) {
                        val r = records[hash] ?: return@launch
                        if (meta != null) {
                            val name = runCatching { TorrentInfo(meta).name() }.getOrNull() ?: r.name
                            records[hash] = r.copy(metadata = meta, name = name)
                            dao.upsert(records[hash]!!.copy(resumeData = data))
                        } else {
                            dao.saveResume(hash, data)
                        }
                    }
                }
                is TorrentErrorAlert -> errors[hash] = alert.error().message ?: alert.filename().orEmpty()
                is StorageMovedAlert -> moved(hash, alert.storagePath(), handle)
                is StorageMovedFailedAlert -> {
                    moving.remove(hash)
                    errors[hash] = alert.error().message ?: alert.filePath().orEmpty()
                }
                else -> when (alert.type()) {
                    AlertType.TORRENT_FINISHED -> finished(hash, handle)
                    else -> Unit
                }
            }
        }
    }

    private fun finished(hash: String, handle: TorrentHandle) {
        val r = records[hash] ?: return
        if (r.finishedAt == null) {
            val at = System.currentTimeMillis()
            records[hash] = r.copy(finishedAt = at)
            scope.launch(Dispatchers.IO) {
                dao.finished(hash, at)
                File(r.dir).let { dir -> handle.torrentFile()?.let { ti -> scanFiles(dir, ti) } }
            }
            if (settings.value.notifications) notices.torrentDone(hash, r.name)
        }
        if (streams[hash] == null && !seeds(records[hash] ?: r, runCatching { handle.status() }.getOrNull())) handle.pause()
        handle.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
    }

    /** Whether complete torrent [r] shares now (Settings → Torrents: seeding, its ratio and time, mobile data). */
    private fun seeds(r: TorrentEntity, st: TorrentStatus?): Boolean {
        val n = net.value
        val since = r.finishedAt ?: System.currentTimeMillis()
        val seconds = st?.seedingDuration()?.takeIf { it > 0 } ?: ((System.currentTimeMillis() - since) / 1000)
        return TorrentRules.seeds(
            settings.value, onMobile = n.cellular && !n.unmetered, uploaded = st?.allTimeUpload() ?: 0,
            size = st?.totalWanted() ?: 0, seedingSeconds = seconds,
        )
    }

    // ---- moving -------------------------------------------------------------------------------

    private val moving: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())

    /** Whether torrent [hash]'s files are being moved. */
    fun isMoving(hash: String): Boolean = hash in moving

    /**
     * Torrent [hash]'s files moved to [dir] (a folder on the phone's own storage): libtorrent
     * moves them and goes on from there, sharing or streaming as before.
     */
    fun move(hash: String, dir: File): Boolean {
        val r = records[hash] ?: return false
        if (File(r.dir).canonicalPath == dir.canonicalPath) return true
        val h = handle(hash) ?: return false
        if (!dir.mkdirs() && !dir.isDirectory) return false
        moving += hash
        errors.remove(hash)
        h.moveStorage(dir.path, MoveFlags.DONT_REPLACE)
        return true
    }

    private fun moved(hash: String, path: String, handle: TorrentHandle) {
        moving.remove(hash)
        val r = records[hash] ?: return
        records[hash] = r.copy(dir = path)
        scope.launch(Dispatchers.IO) {
            dao.setDir(hash, path)
            handle.torrentFile()?.let { ti -> scanFiles(File(path), ti) }
            // The old place's entries leave the phone's media lists.
            handle.torrentFile()?.let { ti -> scanFiles(File(r.dir), ti) }
        }
        handle.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
    }

    private suspend fun scanFiles(dir: File, ti: TorrentInfo) {
        val fs = ti.files()
        for (i in 0 until fs.numFiles()) storage.scan(File(dir, fs.filePath(i)))
    }

    private fun applyNetwork() {
        val m = session ?: return
        val s = settings.value
        runCatching {
            if (waitingForWifi()) m.pause() else m.resume()
            // On mobile data (allowed), no port listens for others: only this phone connects out.
            val n = net.value
            val sp = TorrentRules.pack(s)
            val incoming = !(n.cellular && !n.unmetered)
            sp.setBoolean(settings_pack.bool_types.enable_incoming_tcp.swigValue(), incoming)
            sp.setBoolean(settings_pack.bool_types.enable_incoming_utp.swigValue(), incoming)
            sp.setBoolean(settings_pack.bool_types.enable_upnp.swigValue(), incoming)
            sp.setBoolean(settings_pack.bool_types.enable_natpmp.swigValue(), incoming)
            m.applySettings(sp)
            // Seeding turned on: complete torrents share again (within its ratio and time); off: they stop.
            for (r in records.values.filter { it.finishedAt != null && !it.paused }) {
                val h = handle(r.infoHash) ?: continue
                if (seeds(r, runCatching { h.status() }.getOrNull())) h.resume() else if (streams[r.infoHash] == null) h.pause()
            }
            // Pieces in order (Settings → Torrents), or as libtorrent likes best; a stream keeps its own.
            for (r in records.values) {
                if (streams[r.infoHash] != null) continue
                val h = handle(r.infoHash) ?: continue
                if (s.torrentSequential) h.setFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD) else h.unsetFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD)
            }
        }
    }

    private fun handle(hash: String): TorrentHandle? = runCatching {
        session?.find(Sha1Hash.parseHex(hash))?.takeIf { it.isValid }
    }.getOrNull()

    // ---- adding -------------------------------------------------------------------------------

    /** What a .torrent file holds, or null when it isn't one. */
    suspend fun inspect(bytes: ByteArray, magnet: String? = null): TorrentMeta? = withContext(Dispatchers.IO) {
        if (bytes.isEmpty() || bytes[0] != 'd'.code.toByte()) return@withContext null
        runCatching {
            val ti = TorrentInfo(bytes)
            val fs = ti.files()
            TorrentMeta(
                hash = ti.infoHash().toHex(),
                name = ti.name(),
                bytes = bytes,
                files = (0 until fs.numFiles()).map { TorrentFile(it, fs.filePath(it), fs.fileSize(it)) },
                magnet = magnet,
            )
        }.getOrNull()
    }

    /** A magnet link's metadata, asked of its peers (up to [seconds]); null when none came. */
    suspend fun inspectMagnet(magnet: String, seconds: Int = 90): TorrentMeta? = withContext(Dispatchers.IO) {
        val m = ensureSession() ?: return@withContext null
        val bytes = runCatching { m.fetchMagnet(magnet, seconds, tempDir) }.getOrNull() ?: return@withContext null
        inspect(bytes, magnet)
    }

    /** Add the torrent [meta], downloading the files [wanted] says (all when empty). */
    suspend fun add(meta: TorrentMeta, wanted: List<Boolean> = emptyList(), startNow: Boolean = true): String {
        val m = ensureSession()
        val existing = records[meta.hash]
        val dir = existing?.dir?.let(::File) ?: storage.torrentDir(settings.value)
        val w = if (wanted.isEmpty() || wanted.all { it }) "" else wanted.joinToString("") { if (it) "1" else "0" }
        val r = TorrentEntity(
            infoHash = meta.hash, name = meta.name, magnet = meta.magnet ?: existing?.magnet, metadata = meta.bytes,
            resumeData = existing?.resumeData, dir = dir.path, paused = !startNow, wanted = w,
            addedAt = existing?.addedAt ?: System.currentTimeMillis(),
        )
        records[r.infoHash] = r
        dao.upsert(r)
        if (m != null) {
            val h = handle(r.infoHash)
            if (h == null) restore(m, r) else {
                setWanted(r.infoHash, wanted)
                if (startNow) h.resume()
            }
            // In the list at once: its page opens on it, never on "not in the list" for a second.
            refresh()
        }
        keepAlive()
        return r.infoHash
    }

    /** Add a magnet link straight away (its files chosen later): every file wanted. */
    suspend fun addMagnet(magnet: String, startNow: Boolean = true): String? {
        val hash = Links.magnetHash(magnet)?.takeIf { it.length == 40 } ?: return null
        val m = ensureSession()
        val existing = records[hash]
        val r = existing ?: TorrentEntity(
            infoHash = hash, name = Links.magnetName(magnet) ?: hash, magnet = magnet,
            dir = storage.torrentDir(settings.value).path, paused = !startNow,
        )
        records[hash] = r
        dao.upsert(r)
        if (m != null) {
            if (handle(hash) == null) restore(m, r)
            refresh()
        }
        keepAlive()
        return hash
    }

    // ---- what the person does ----------------------------------------------------------------

    fun pause(hash: String) = scope.launch(Dispatchers.IO) {
        records[hash]?.let { records[hash] = it.copy(paused = true) }
        dao.setPaused(hash, true)
        handle(hash)?.let {
            it.pause()
            it.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
        }
    }

    fun resume(hash: String) = scope.launch(Dispatchers.IO) {
        records[hash]?.let { records[hash] = it.copy(paused = false) }
        dao.setPaused(hash, false)
        val m = ensureSession()
        val h = handle(hash)
        if (h == null && m != null) records[hash]?.let { restore(m, it) } else h?.resume()
        keepAlive()
    }

    fun remove(hash: String, deleteFiles: Boolean) = scope.launch(Dispatchers.IO) {
        val r = records.remove(hash)
        streams.remove(hash)
        handle(hash)?.let { h ->
            session?.remove(h, if (deleteFiles) SessionHandle.DELETE_FILES else SessionHandle.DELETE_PARTFILE)
        }
        dao.delete(hash)
        File(tempDir, "$hash.resume").delete()
        if (deleteFiles && r != null) scope.launch(Dispatchers.IO) {
            delay(1_500)
            r.metadata?.let { runCatching { TorrentInfo(it) }.getOrNull() }?.let { scanFiles(File(r.dir), it) }
        }
        _torrents.value = _torrents.value.filterNot { it.hash == hash }
    }

    fun setWanted(hash: String, wanted: List<Boolean>) {
        val w = if (wanted.isEmpty() || wanted.all { it }) "" else wanted.joinToString("") { if (it) "1" else "0" }
        records[hash]?.let { records[hash] = it.copy(wanted = w) }
        scope.launch(Dispatchers.IO) { dao.setWanted(hash, w) }
        handle(hash)?.let { h ->
            val n = h.torrentFile()?.numFiles() ?: return
            h.prioritizeFiles(Array(n) { i -> if (wanted.getOrElse(i) { true }) Priority.DEFAULT else Priority.IGNORE })
        }
    }

    private fun saveAll() {
        for (hash in records.keys) handle(hash)?.takeIf { it.needSaveResumeData() }?.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
    }

    /** The app goes to the background: what changed is written down now. */
    fun flush() = scope.launch(Dispatchers.IO) { saveAll() }

    // ---- streaming ----------------------------------------------------------------------------

    /** The file [index] of torrent [hash] on disk (it may not be complete). */
    fun fileOf(hash: String, index: Int): File? {
        val r = records[hash] ?: return null
        val path = _torrents.value.firstOrNull { it.hash == hash }?.files?.getOrNull(index)?.path
            ?: handle(hash)?.torrentFile()?.files()?.filePath(index) ?: return null
        return File(r.dir, path)
    }

    fun fileSize(hash: String, index: Int): Long =
        handle(hash)?.torrentFile()?.files()?.fileSize(index) ?: _torrents.value.firstOrNull { it.hash == hash }?.files?.getOrNull(index)?.size ?: -1

    /** Play file [index] while it downloads: wanted first, its ends first, then in order. */
    fun startStream(hash: String, index: Int) {
        streams[hash] = index
        lastAhead.remove(hash)
        if (records[hash]?.paused == true) resume(hash)
        val h = handle(hash) ?: return
        h.resume()
        if (h.filePriority(index) == Priority.IGNORE) h.filePriority(index, Priority.DEFAULT)
        h.setFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD)
        readAhead(hash, index, 0)
    }

    fun stopStream(hash: String) {
        streams.remove(hash) ?: return
        lastAhead.remove(hash)
        handle(hash)?.let {
            if (!settings.value.torrentSequential) it.unsetFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD)
            it.clearPieceDeadlines()
            val r = records[hash]
            if (r?.finishedAt != null && !seeds(r, runCatching { it.status() }.getOrNull())) it.pause()
        }
    }

    private fun pieceAt(ti: TorrentInfo, index: Int, offset: Long): Int =
        ti.mapFile(index, offset.coerceIn(0, (ti.files().fileSize(index) - 1).coerceAtLeast(0)), 1).piece()

    /** The player reads file [index] at [offset]: the pieces from there get deadlines. */
    fun readAhead(hash: String, index: Int, offset: Long) {
        val h = handle(hash) ?: return
        val ti = h.torrentFile() ?: return
        val size = ti.files().fileSize(index)
        val first = pieceAt(ti, index, 0)
        val last = pieceAt(ti, index, size - 1)
        val at = pieceAt(ti, index, offset)
        if (lastAhead[hash] == at) return
        lastAhead[hash] = at
        val plan = StreamPlanner.plan(first, last, at, ti.pieceLength())
        h.clearPieceDeadlines()
        if (offset == 0L) {
            for (p in plan.head) if (!h.havePiece(p)) h.setPieceDeadline(p, 50)
            for (p in plan.tail) if (!h.havePiece(p)) h.setPieceDeadline(p, 100)
        }
        for ((p, ms) in StreamPlanner.deadlines(plan.ahead)) if (!h.havePiece(p)) h.setPieceDeadline(p, ms)
    }

    /** Whether bytes [offset]..[offset]+[length]-1 of file [index] are here. */
    fun available(hash: String, index: Int, offset: Long, length: Int): Boolean {
        val h = handle(hash) ?: return records[hash]?.finishedAt != null
        val ti = h.torrentFile() ?: return false
        val from = pieceAt(ti, index, offset)
        val to = pieceAt(ti, index, offset + length - 1)
        for (p in from..to) if (!h.havePiece(p)) return false
        return true
    }

    /**
     * How many bytes of file [index] from [offset] (at most [max]) can be read now: the rest of
     * the piece holding [offset] when it is here, else 0. A complete torrent: all of them.
     */
    fun readable(hash: String, index: Int, offset: Long, max: Int): Int {
        val r = records[hash] ?: return 0
        val h = handle(hash) ?: return if (r.finishedAt != null) max else 0
        val ti = h.torrentFile() ?: return 0
        val req = ti.mapFile(index, offset, 1)
        if (!h.havePiece(req.piece())) return 0
        val inPiece = ti.pieceSize(req.piece()) - req.start()
        return minOf(max.toLong(), inPiece.toLong()).toInt().coerceAtLeast(1)
    }

    /** What has come of file [index], in [buckets] parts (the player's seek bar). */
    fun availability(hash: String, index: Int, buckets: Int): FloatArray? {
        val h = handle(hash) ?: return null
        val ti = h.torrentFile() ?: return null
        val size = ti.files().fileSize(index)
        return StreamPlanner.availability({ h.havePiece(it) }, pieceAt(ti, index, 0), pieceAt(ti, index, size - 1), buckets)
    }

    // ---- the list -----------------------------------------------------------------------------

    private fun refresh() {
        val waiting = waitingForWifi()
        _torrents.value = records.values.sortedByDescending { it.addedAt }.map { r ->
            val h = handle(r.infoHash)
            val st = runCatching { h?.status() }.getOrNull()
            val ti = runCatching { h?.torrentFile() }.getOrNull()
            val files = if (ti != null) {
                val progress = runCatching { h!!.fileProgress(TorrentHandle.PIECE_GRANULARITY) }.getOrNull()
                val fs = ti.files()
                (0 until fs.numFiles()).map { i ->
                    TorrentFile(i, fs.filePath(i), fs.fileSize(i), progress?.getOrNull(i) ?: 0, r.wanted.getOrNull(i) != '0')
                }
            } else {
                r.metadata?.let { b -> runCatching { TorrentInfo(b) }.getOrNull() }?.let { t ->
                    val fs = t.files()
                    (0 until fs.numFiles()).map { i -> TorrentFile(i, fs.filePath(i), fs.fileSize(i), 0, r.wanted.getOrNull(i) != '0') }
                } ?: emptyList()
            }
            // Complete and past its ratio or time, or on mobile data it may not share on: it stops.
            val sharing = r.finishedAt != null && st?.isSeeding == true && seeds(r, st)
            if (r.finishedAt != null && !sharing && !r.paused && streams[r.infoHash] == null && h != null &&
                st?.isSeeding == true && !waiting
            ) {
                runCatching { h.pause() }
            }
            val phase = when {
                errors[r.infoHash] != null -> TorrentPhase.ERROR
                r.infoHash in moving -> TorrentPhase.MOVING
                r.finishedAt != null && streams[r.infoHash] == null -> if (sharing) TorrentPhase.SEEDING else TorrentPhase.COMPLETE
                r.paused -> TorrentPhase.PAUSED
                waiting -> TorrentPhase.WAITING_WIFI
                st == null -> TorrentPhase.METADATA
                st.state() == TorrentStatus.State.DOWNLOADING_METADATA -> TorrentPhase.METADATA
                st.state() == TorrentStatus.State.CHECKING_FILES || st.state() == TorrentStatus.State.CHECKING_RESUME_DATA -> TorrentPhase.CHECKING
                st.isSeeding -> TorrentPhase.SEEDING
                st.isFinished -> TorrentPhase.COMPLETE
                else -> TorrentPhase.DOWNLOADING
            }
            if (ti != null && r.metadata == null && askedMeta.add(r.infoHash)) {
                // A magnet link's metadata came: asked for, to keep (the alert above keeps it).
                h?.saveResumeData(TorrentHandle.SAVE_INFO_DICT)
            }
            TorrentView(
                hash = r.infoHash,
                name = st?.name()?.takeIf { it.isNotBlank() } ?: r.name,
                phase = phase,
                size = st?.totalWanted()?.takeIf { it > 0 } ?: files.filter { it.wanted }.sumOf { it.size },
                done = st?.totalWantedDone() ?: 0,
                downSpeed = st?.downloadPayloadRate()?.toLong() ?: 0,
                upSpeed = st?.uploadPayloadRate()?.toLong() ?: 0,
                seeds = st?.numSeeds() ?: 0,
                peers = st?.numPeers() ?: 0,
                files = files,
                dir = r.dir,
                addedAt = r.addedAt,
                error = errors[r.infoHash],
                streaming = streams[r.infoHash],
            )
        }
        if (busy()) keepAlive()
        TransfersWorker.wakeFor(context, "torrents", Upkeep.wakes(waitsFor(), settings.value.copy(wifiOnly = !settings.value.torrentMobileData)))
    }
}
