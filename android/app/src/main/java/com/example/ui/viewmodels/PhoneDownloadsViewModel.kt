package com.example.ui.viewmodels

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.example.AppContainer
import com.example.data.DdmSettings
import com.example.data.PairedComputerEntity
import com.example.data.PhoneDownloadEntity
import com.example.data.PhoneDownloadStatus
import com.example.downloads.PhoneDownloadManager
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.torrent.LibtorrentController
import com.example.torrent.TorrentItem
import com.example.torrent.TorrentUiStatus
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

enum class PhoneDownloadFilter {
    ALL,
    ACTIVE,
    TORRENTS,
    COMPLETED
}

data class PhoneDownloadsUiState(
    val filter: PhoneDownloadFilter = PhoneDownloadFilter.ALL,
    val downloads: List<PhoneDownloadEntity> = emptyList(),
    val torrents: List<TorrentItem> = emptyList(),
    val pairedComputers: List<PairedComputerEntity> = emptyList(),
    val totalSpeedBytesPerSec: Long = 0L,
    val activeCount: Int = 0,
    val waitingWifiCount: Int = 0,
    val settings: DdmSettings = DdmSettings(),
    val selectedTorrentForFiles: TorrentItem? = null
)

class PhoneDownloadsViewModel(
    private val phoneDownloadManager: PhoneDownloadManager,
    private val torrentController: LibtorrentController,
    private val desktopRepository: DesktopRepository,
    private val remoteClient: DesktopRemoteClient,
    private val settingsFlow: StateFlow<DdmSettings>
) : ViewModel() {

    private val filterFlow = MutableStateFlow(PhoneDownloadFilter.ALL)
    private val fileDialogHashFlow = MutableStateFlow<String?>(null)

    val uiState: StateFlow<PhoneDownloadsUiState> = combine(
        filterFlow,
        phoneDownloadManager.downloads,
        torrentController.torrents,
        desktopRepository.pairedComputers,
        settingsFlow,
        fileDialogHashFlow
    ) { values ->
        val filter = values[0] as PhoneDownloadFilter
        @Suppress("UNCHECKED_CAST")
        val allDownloads = values[1] as List<PhoneDownloadEntity>
        @Suppress("UNCHECKED_CAST")
        val allTorrents = values[2] as List<TorrentItem>
        @Suppress("UNCHECKED_CAST")
        val paired = values[3] as List<PairedComputerEntity>
        val settings = values[4] as DdmSettings
        val selectedHash = values[5] as String?

        val filteredDownloads = when (filter) {
            PhoneDownloadFilter.ALL -> allDownloads
            PhoneDownloadFilter.ACTIVE -> allDownloads.filter {
                it.statusEnum == PhoneDownloadStatus.DOWNLOADING ||
                    it.statusEnum == PhoneDownloadStatus.CONNECTING ||
                    it.statusEnum == PhoneDownloadStatus.QUEUED ||
                    it.statusEnum == PhoneDownloadStatus.WAITING_WIFI
            }
            PhoneDownloadFilter.TORRENTS -> emptyList()
            PhoneDownloadFilter.COMPLETED -> allDownloads.filter {
                it.statusEnum == PhoneDownloadStatus.COMPLETED
            }
        }

        val filteredTorrents = when (filter) {
            PhoneDownloadFilter.ALL, PhoneDownloadFilter.TORRENTS -> allTorrents
            PhoneDownloadFilter.ACTIVE -> allTorrents.filter {
                it.status == TorrentUiStatus.DOWNLOADING ||
                    it.status == TorrentUiStatus.DOWNLOADING_METADATA ||
                    it.status == TorrentUiStatus.CHECKING
            }
            PhoneDownloadFilter.COMPLETED -> allTorrents.filter {
                it.status == TorrentUiStatus.COMPLETED || it.status == TorrentUiStatus.SEEDING
            }
        }

        val activeDownloads = allDownloads.count {
            it.statusEnum == PhoneDownloadStatus.DOWNLOADING ||
                it.statusEnum == PhoneDownloadStatus.CONNECTING
        }
        val activeTorrents = allTorrents.count {
            it.status == TorrentUiStatus.DOWNLOADING ||
                it.status == TorrentUiStatus.DOWNLOADING_METADATA
        }
        val totalSpeed = allDownloads.sumOf { it.speedBytesPerSec } + allTorrents.sumOf { it.downloadRate }
        val waitingWifi = allDownloads.count { it.statusEnum == PhoneDownloadStatus.WAITING_WIFI }

        PhoneDownloadsUiState(
            filter = filter,
            downloads = filteredDownloads,
            torrents = filteredTorrents,
            pairedComputers = paired,
            totalSpeedBytesPerSec = totalSpeed,
            activeCount = activeDownloads + activeTorrents,
            waitingWifiCount = waitingWifi,
            settings = settings,
            selectedTorrentForFiles = selectedHash?.let { h -> allTorrents.firstOrNull { it.infoHash == h } }
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000L), PhoneDownloadsUiState())

    fun setFilter(filter: PhoneDownloadFilter) {
        filterFlow.value = filter
    }

    fun addLink(url: String, targetComputerId: String?, startNow: Boolean) {
        val trimmed = url.trim()
        if (trimmed.isEmpty()) return

        if (targetComputerId != null) {
            val comp = desktopRepository.pairedComputers.value.firstOrNull { it.id == targetComputerId } ?: return
            viewModelScope.launch {
                remoteClient.addUrl(comp, trimmed, start = startNow)
                desktopRepository.refreshNow()
            }
            return
        }

        if (trimmed.startsWith("magnet:", ignoreCase = true)) {
            torrentController.addMagnet(trimmed)
        } else {
            phoneDownloadManager.enqueueHttpDownload(url = trimmed, startImmediately = startNow)
        }
    }

    fun addTorrentBytes(bytes: ByteArray, fileName: String, targetComputerId: String?, startNow: Boolean) {
        if (targetComputerId != null) {
            val comp = desktopRepository.pairedComputers.value.firstOrNull { it.id == targetComputerId } ?: return
            viewModelScope.launch {
                remoteClient.uploadTorrent(comp, bytes, start = startNow)
                desktopRepository.refreshNow()
            }
            return
        }
        torrentController.addTorrentBytes(bytes, fileName)
    }

    fun pauseDownload(id: String) = phoneDownloadManager.pause(id)
    fun resumeDownload(id: String) = phoneDownloadManager.resume(id)
    fun deleteDownload(id: String, deleteFile: Boolean) = phoneDownloadManager.delete(id, deleteFile)

    fun pauseTorrent(infoHash: String) = torrentController.pause(infoHash)
    fun resumeTorrent(infoHash: String) = torrentController.resume(infoHash)
    fun removeTorrent(infoHash: String, deleteFiles: Boolean) = torrentController.remove(infoHash, deleteFiles)
    fun setTorrentFileSelected(infoHash: String, fileIndex: Int, selected: Boolean) =
        torrentController.setFileSelected(infoHash, fileIndex, selected)

    fun openTorrentFilesDialog(infoHash: String?) {
        fileDialogHashFlow.value = infoHash
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            val settingsState = container.settingsRepository.settingsFlow
                .stateIn(container.appScope, SharingStarted.Eagerly, DdmSettings())
            return PhoneDownloadsViewModel(
                phoneDownloadManager = container.phoneDownloadManager,
                torrentController = container.torrentController,
                desktopRepository = container.desktopRepository,
                remoteClient = container.remoteClient,
                settingsFlow = settingsState
            ) as T
        }
    }
}
