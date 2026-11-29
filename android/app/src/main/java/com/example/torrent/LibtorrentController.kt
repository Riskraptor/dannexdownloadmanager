package com.example.torrent

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.Base64
import com.example.data.DdmSettings
import com.example.data.SettingsRepository
import com.example.data.TorrentRecordDao
import com.example.data.TorrentRecordEntity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import org.libtorrent4j.Priority
import org.libtorrent4j.SessionManager
import org.libtorrent4j.SessionParams
import org.libtorrent4j.SettingsPack
import org.libtorrent4j.Sha1Hash
import org.libtorrent4j.TorrentFlags
import org.libtorrent4j.TorrentHandle
import org.libtorrent4j.TorrentInfo
import org.libtorrent4j.TorrentStatus
import org.libtorrent4j.swig.torrent_flags_t
import java.io.File
import java.util.UUID

/**
 * Manages libtorrent4j session lifecycle, Room persistence, mobile-data gating,
 * file selection, and sequential piece prioritization for streaming video playback.
 */
class LibtorrentController(
    private val context: Context,
    private val torrentDao: TorrentRecordDao,
    private val settingsRepository: SettingsRepository,
    private val scope: CoroutineScope
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val torrentRootDir = File(context.filesDir, "downloads/torrents").apply { mkdirs() }
    private var sessionManager: SessionManager? = null
    private var nativeReady = false
    private val streamingHashes = mutableSetOf<String>()

    private val _torrents = MutableStateFlow<List<TorrentItem>>(emptyList())
    val torrents: StateFlow<List<TorrentItem>> = _torrents.asStateFlow()

    init {
        scope.launch(Dispatchers.IO) {
            startSessionSafely()
            restoreSavedTorrents()
            observeSettingsLoop()
        }
        scope.launch(Dispatchers.IO) {
            pollTorrentsLoop()
        }
    }

    private fun startSessionSafely() {
        runCatching {
            val mgr = sessionManager ?: SessionManager().also { sessionManager = it }
            val sp = SettingsPack().apply {
                setEnableDht(true)
            }
            mgr.start(SessionParams(sp))
            nativeReady = true
        }.onFailure {
            nativeReady = false
        }
    }

    private suspend fun restoreSavedTorrents() {
        val saved = torrentDao.observeAll().first()
        for (rec in saved) {
            if (!nativeReady) break
            val dir = File(rec.saveDir).apply { mkdirs() }
            val mgr = sessionManager ?: break
            if (rec.torrentBytesBase64.isNotBlank()) {
                runCatching {
                    val bytes = Base64.decode(rec.torrentBytesBase64, Base64.NO_WRAP)
                    mgr.download(TorrentInfo(bytes), dir)
                }
            } else if (rec.sourceUri.startsWith("magnet:", ignoreCase = true)) {
                runCatching {
                    mgr.download(rec.sourceUri, dir, torrent_flags_t())
                }
            }
        }
        syncUiStateFromDbAndSession()
    }

    private suspend fun observeSettingsLoop() {
        settingsRepository.settingsFlow.collect { settings ->
            applySettings(settings)
        }
    }

    private fun applySettings(settings: DdmSettings) {
        val mgr = sessionManager ?: return
        if (!nativeReady) return
        runCatching {
            val sp = SettingsPack().apply {
                uploadRateLimit(settings.torrentUploadLimitKbps * 1024)
                val wifiAllowed = !isOnMeteredCellular() || settings.torrentAllowMobileData
                if (!wifiAllowed) {
                    setEnableDht(false)
                    setEnableLsd(false)
                } else {
                    setEnableDht(true)
                    setEnableLsd(true)
                }
            }
            mgr.applySettings(sp)
            if (!settings.torrentAllowMobileData && isOnMeteredCellular()) {
                mgr.pause()
            } else {
                mgr.resume()
            }
        }
    }

    fun addMagnet(magnetUri: String) {
        scope.launch(Dispatchers.IO) {
            val hash = extractBtih(magnetUri) ?: UUID.randomUUID().toString()
            val name = extractDisplayName(magnetUri) ?: "Magnet download"
            val dir = File(torrentRootDir, hash).apply { mkdirs() }
            val record = TorrentRecordEntity(
                infoHash = hash,
                name = name,
                sourceUri = magnetUri,
                saveDir = dir.absolutePath,
                status = TorrentUiStatus.DOWNLOADING_METADATA.name
            )
            torrentDao.upsert(record)
            val mgr = sessionManager
            if (nativeReady && mgr != null) {
                runCatching {
                    mgr.download(magnetUri, dir, torrent_flags_t())
                }
            }
            syncUiStateFromDbAndSession()
        }
    }

    fun addTorrentBytes(bytes: ByteArray, fallbackName: String = "Torrent") {
        if (bytes.size > 10 * 1024 * 1024) return
        scope.launch(Dispatchers.IO) {
            val info = runCatching { TorrentInfo(bytes) }.getOrNull()
            val hash = info?.infoHash()?.toHex() ?: UUID.randomUUID().toString()
            val name = info?.name()?.takeIf { it.isNotBlank() } ?: fallbackName
            val dir = File(torrentRootDir, hash).apply { mkdirs() }
            val files = info?.let { extractFiles(it, null) }.orEmpty()

            val record = TorrentRecordEntity(
                infoHash = hash,
                name = name,
                sourceUri = "",
                torrentBytesBase64 = Base64.encodeToString(bytes, Base64.NO_WRAP),
                saveDir = dir.absolutePath,
                totalBytes = info?.totalSize() ?: 0L,
                status = TorrentUiStatus.DOWNLOADING.name,
                filesJson = json.encodeToString(files)
            )
            torrentDao.upsert(record)
            val mgr = sessionManager
            if (nativeReady && mgr != null && info != null) {
                runCatching {
                    mgr.download(info, dir)
                }
            }
            syncUiStateFromDbAndSession()
        }
    }

    fun pause(infoHash: String) {
        scope.launch(Dispatchers.IO) {
            findHandle(infoHash)?.pause()
            torrentDao.getByHash(infoHash)?.let {
                torrentDao.upsert(it.copy(status = TorrentUiStatus.PAUSED.name, updatedAtMs = System.currentTimeMillis()))
            }
            syncUiStateFromDbAndSession()
        }
    }

    fun resume(infoHash: String) {
        scope.launch(Dispatchers.IO) {
            findHandle(infoHash)?.resume()
            torrentDao.getByHash(infoHash)?.let {
                torrentDao.upsert(it.copy(status = TorrentUiStatus.DOWNLOADING.name, updatedAtMs = System.currentTimeMillis()))
            }
            syncUiStateFromDbAndSession()
        }
    }

    fun remove(infoHash: String, deleteFiles: Boolean) {
        scope.launch(Dispatchers.IO) {
            val handle = findHandle(infoHash)
            val mgr = sessionManager
            if (handle != null && nativeReady && mgr != null) {
                runCatching {
                    mgr.remove(handle)
                }
            }
            if (deleteFiles) {
                torrentDao.getByHash(infoHash)?.let {
                    runCatching { File(it.saveDir).deleteRecursively() }
                }
            }
            streamingHashes.remove(infoHash)
            torrentDao.deleteByHash(infoHash)
            syncUiStateFromDbAndSession()
        }
    }

    fun setFileSelected(infoHash: String, fileIndex: Int, selected: Boolean) {
        scope.launch(Dispatchers.IO) {
            val handle = findHandle(infoHash)
            if (handle != null && handle.isValid) {
                handle.filePriority(fileIndex, if (selected) Priority.DEFAULT else Priority.IGNORE)
            }
            val rec = torrentDao.getByHash(infoHash) ?: return@launch
            val files = runCatching {
                json.decodeFromString<List<TorrentFileItem>>(rec.filesJson)
            }.getOrDefault(emptyList()).map { item ->
                if (item.index == fileIndex) item.copy(selected = selected) else item
            }
            torrentDao.upsert(rec.copy(filesJson = json.encodeToString(files)))
            syncUiStateFromDbAndSession()
        }
    }

    /**
     * Enables sequential streaming mode on [infoHash] for [fileIndex] at [byteOffset].
     * Prioritizes the file's header + footer pieces first, then sequential lookahead pieces.
     */
    fun prioritizeForStreaming(infoHash: String, fileIndex: Int, byteOffset: Long) {
        streamingHashes.add(infoHash)
        val handle = findHandle(infoHash) ?: return
        if (!handle.isValid) return
        val info = handle.torrentFile() ?: return
        val fs = info.files()
        if (fileIndex !in 0 until fs.numFiles()) return

        runCatching {
            handle.setFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD)
            val fileSize = fs.fileSize(fileIndex)
            val startReq = info.mapFile(fileIndex, 0L, 1)
            val endReq = info.mapFile(fileIndex, (fileSize - 1L).coerceAtLeast(0L), 1)
            val curReq = info.mapFile(fileIndex, byteOffset.coerceIn(0L, (fileSize - 1L).coerceAtLeast(0L)), 1)

            val window = TorrentStreamPlanner.planStreamingPieces(
                fileFirstPiece = startReq.piece(),
                fileLastPiece = endReq.piece(),
                currentPiece = curReq.piece()
            )
            for (p in window.headerPieces) {
                if (!handle.havePiece(p)) handle.piecePriority(p, Priority.TOP_PRIORITY)
            }
            for (p in window.footerPieces) {
                if (!handle.havePiece(p)) handle.piecePriority(p, Priority.TOP_PRIORITY)
            }
            for (p in window.lookaheadPieces) {
                if (!handle.havePiece(p)) handle.piecePriority(p, Priority.SIX)
            }
        }
    }

    fun resolveFileOnDisk(infoHash: String, fileIndex: Int): File? {
        val item = _torrents.value.firstOrNull { it.infoHash == infoHash } ?: return null
        val fileItem = item.files.firstOrNull { it.index == fileIndex } ?: return null
        return File(item.saveDir, fileItem.path)
    }

    fun isRangeAvailable(infoHash: String, fileIndex: Int, offset: Long, length: Int): Boolean {
        val handle = findHandle(infoHash) ?: return true
        if (!handle.isValid) return true
        val info = handle.torrentFile() ?: return true
        val startPiece = info.mapFile(fileIndex, offset.coerceAtLeast(0L), 1).piece()
        val endPiece = info.mapFile(fileIndex, (offset + length - 1).coerceAtLeast(0L), 1).piece()
        for (p in startPiece..endPiece) {
            if (!handle.havePiece(p)) return false
        }
        return true
    }

    private suspend fun pollTorrentsLoop() {
        while (scope.isActive) {
            syncUiStateFromDbAndSession()
            delay(1_000L)
        }
    }

    private suspend fun syncUiStateFromDbAndSession() {
        val records = torrentDao.observeAll().first()
        val settings = settingsRepository.settingsFlow.first()
        val items = records.map { rec ->
            val handle = findHandle(rec.infoHash)
            if (handle != null && handle.isValid) {
                val st = handle.status()
                val info = handle.torrentFile()
                val fileProgress = runCatching { handle.fileProgress() }.getOrNull()
                val files = if (info != null) {
                    extractFiles(info, fileProgress, handle)
                } else {
                    runCatching { json.decodeFromString<List<TorrentFileItem>>(rec.filesJson) }.getOrDefault(emptyList())
                }

                val uiStatus = mapHandleState(st)
                if (uiStatus == TorrentUiStatus.SEEDING && !settings.torrentSeedAfterDone) {
                    runCatching { handle.pause() }
                }

                TorrentItem(
                    infoHash = rec.infoHash,
                    name = st.name().takeIf { it.isNotBlank() } ?: rec.name,
                    totalBytes = st.totalWanted().takeIf { it > 0L } ?: rec.totalBytes,
                    downloadedBytes = st.totalWantedDone(),
                    downloadRate = st.downloadPayloadRate().toLong(),
                    uploadRate = st.uploadPayloadRate().toLong(),
                    seeds = st.numSeeds(),
                    peers = st.numPeers(),
                    status = if (uiStatus == TorrentUiStatus.SEEDING && !settings.torrentSeedAfterDone) {
                        TorrentUiStatus.COMPLETED
                    } else {
                        uiStatus
                    },
                    files = files,
                    saveDir = rec.saveDir,
                    isStreaming = rec.infoHash in streamingHashes,
                    errorMessage = rec.errorMessage
                )
            } else {
                val files = runCatching {
                    json.decodeFromString<List<TorrentFileItem>>(rec.filesJson)
                }.getOrDefault(emptyList())
                TorrentItem(
                    infoHash = rec.infoHash,
                    name = rec.name,
                    totalBytes = rec.totalBytes,
                    downloadedBytes = rec.downloadedBytes,
                    downloadRate = rec.downloadRate,
                    uploadRate = rec.uploadRate,
                    seeds = rec.seeds,
                    peers = rec.peers,
                    status = runCatching { TorrentUiStatus.valueOf(rec.status) }
                        .getOrDefault(TorrentUiStatus.PAUSED),
                    files = files,
                    saveDir = rec.saveDir,
                    isStreaming = rec.infoHash in streamingHashes,
                    errorMessage = rec.errorMessage
                )
            }
        }
        _torrents.value = items
    }

    private fun extractFiles(
        info: TorrentInfo,
        progress: LongArray?,
        handle: TorrentHandle? = null
    ): List<TorrentFileItem> {
        val fs = info.files()
        return (0 until fs.numFiles()).map { idx ->
            val path = fs.filePath(idx)
            val name = fs.fileName(idx)
            val size = fs.fileSize(idx)
            val done = progress?.getOrNull(idx) ?: 0L
            val selected = handle?.let {
                runCatching { it.filePriority(idx) != Priority.IGNORE }.getOrDefault(true)
            } ?: true
            TorrentFileItem(
                index = idx,
                path = path,
                name = name,
                sizeBytes = size,
                downloadedBytes = done,
                selected = selected
            )
        }
    }

    private fun mapHandleState(st: TorrentStatus): TorrentUiStatus {
        if (st.flags().and_(TorrentFlags.PAUSED).to_int() != 0) {
            return if (st.isFinished) TorrentUiStatus.COMPLETED else TorrentUiStatus.PAUSED
        }
        return when (st.state()) {
            TorrentStatus.State.CHECKING_FILES,
            TorrentStatus.State.CHECKING_RESUME_DATA -> TorrentUiStatus.CHECKING
            TorrentStatus.State.DOWNLOADING_METADATA -> TorrentUiStatus.DOWNLOADING_METADATA
            TorrentStatus.State.DOWNLOADING -> TorrentUiStatus.DOWNLOADING
            TorrentStatus.State.FINISHED -> TorrentUiStatus.COMPLETED
            TorrentStatus.State.SEEDING -> TorrentUiStatus.SEEDING
            else -> TorrentUiStatus.PAUSED
        }
    }

    private fun findHandle(infoHash: String): TorrentHandle? {
        val mgr = sessionManager ?: return null
        if (!nativeReady) return null
        return runCatching {
            if (infoHash.length == 40) mgr.find(Sha1Hash.parseHex(infoHash)) else null
        }.getOrNull()
    }

    private fun extractBtih(magnet: String): String? {
        val regex = Regex("""xt=urn:btih:([a-fA-F0-9]{40})""")
        return regex.find(magnet)?.groupValues?.getOrNull(1)?.lowercase()
    }

    private fun extractDisplayName(magnet: String): String? {
        val regex = Regex("""[?&]dn=([^&]+)""")
        val encoded = regex.find(magnet)?.groupValues?.getOrNull(1) ?: return null
        return runCatching {
            java.net.URLDecoder.decode(encoded, "UTF-8")
        }.getOrNull()
    }

    private fun isOnMeteredCellular(): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            ?: return false
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) &&
            !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }
}
