package com.example.ui.viewmodels

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.example.AppContainer
import com.example.data.DdmSettings
import com.example.data.PairedComputerEntity
import com.example.data.SettingsRepository
import com.example.downloads.PhoneDownloadManager
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.remote.RemoteResult
import com.example.remote.VideoQualityOption
import com.example.torrent.LibtorrentController
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class IncomingSharePayload(
    val title: String? = null,
    val text: String? = null,
    val url: String? = null,
    val torrentBytes: ByteArray? = null,
    val torrentFileName: String? = null
) {
    val displayLabel: String
        get() = torrentFileName
            ?: url?.takeIf { it.isNotBlank() }
            ?: text?.takeIf { it.isNotBlank() }
            ?: title.orEmpty()
}

sealed interface ShareSheetState {
    data object PickingTarget : ShareSheetState
    data object Sending : ShareSheetState
    data class NeedsVideoQuality(val computer: PairedComputerEntity) : ShareSheetState
    data class Completed(val sentToComputerName: String?) : ShareSheetState
    data class Failed(val message: String) : ShareSheetState
}

class ShareSheetViewModel(
    private val phoneDownloadManager: PhoneDownloadManager,
    private val torrentController: LibtorrentController,
    private val desktopRepository: DesktopRepository,
    private val remoteClient: DesktopRemoteClient,
    private val settingsRepository: SettingsRepository
) : ViewModel() {

    val pairedComputers: StateFlow<List<PairedComputerEntity>> = desktopRepository.pairedComputers
    val settings: StateFlow<DdmSettings> = settingsRepository.settingsFlow
        .stateIn(viewModelScope, SharingStarted.Eagerly, DdmSettings())

    private val _state = MutableStateFlow<ShareSheetState>(ShareSheetState.PickingTarget)
    val state: StateFlow<ShareSheetState> = _state.asStateFlow()

    private var activePayload: IncomingSharePayload? = null

    fun setPayload(payload: IncomingSharePayload) {
        activePayload = payload
        _state.value = ShareSheetState.PickingTarget
        viewModelScope.launch {
            val currentSettings = settingsRepository.settingsFlow.first()
            val defaultTarget = currentSettings.defaultShareTarget
            if (defaultTarget == DdmSettings.SHARE_TARGET_PHONE) {
                sendToPhone(payload, rememberChoice = false)
            } else if (defaultTarget != DdmSettings.SHARE_TARGET_ASK) {
                val comp = pairedComputers.value.firstOrNull { it.id == defaultTarget }
                if (comp != null) {
                    val quality = currentSettings.defaultVideoQuality.takeIf { it != VideoQualityOption.ASK }
                    sendToComputer(payload, comp, quality?.wireValue, rememberChoice = false)
                }
            }
        }
    }

    fun sendToPhone(payload: IncomingSharePayload, rememberChoice: Boolean) {
        viewModelScope.launch {
            if (rememberChoice) {
                settingsRepository.setDefaultShareTarget(DdmSettings.SHARE_TARGET_PHONE)
            }
            val torrentBytes = payload.torrentBytes
            val rawUrl = payload.url ?: extractFirstUrl(payload.text.orEmpty())
            when {
                torrentBytes != null -> {
                    torrentController.addTorrentBytes(torrentBytes, payload.torrentFileName ?: "Torrent")
                    _state.value = ShareSheetState.Completed(null)
                }
                rawUrl != null && rawUrl.startsWith("magnet:", ignoreCase = true) -> {
                    torrentController.addMagnet(rawUrl)
                    _state.value = ShareSheetState.Completed(null)
                }
                rawUrl != null -> {
                    phoneDownloadManager.enqueueHttpDownload(url = rawUrl, title = payload.title)
                    _state.value = ShareSheetState.Completed(null)
                }
                else -> {
                    _state.value = ShareSheetState.Failed("No downloadable link found")
                }
            }
        }
    }

    fun sendToComputer(
        payload: IncomingSharePayload,
        computer: PairedComputerEntity,
        qualityWireValue: String?,
        rememberChoice: Boolean
    ) {
        activePayload = payload
        _state.value = ShareSheetState.Sending
        viewModelScope.launch {
            if (rememberChoice) {
                settingsRepository.setDefaultShareTarget(computer.id)
            }

            val torrentBytes = payload.torrentBytes
            if (torrentBytes != null) {
                when (val res = remoteClient.uploadTorrent(computer, torrentBytes, start = true)) {
                    is RemoteResult.Success -> _state.value = ShareSheetState.Completed(computer.name)
                    is RemoteResult.PayloadTooLarge -> _state.value = ShareSheetState.Failed("Torrent exceeds 10 MB")
                    is RemoteResult.HttpError -> _state.value = ShareSheetState.Failed(res.message)
                    is RemoteResult.NetworkError -> _state.value = ShareSheetState.Failed(res.message)
                    else -> _state.value = ShareSheetState.Failed("Could not send torrent")
                }
                return@launch
            }

            val res = remoteClient.share(
                computer = computer,
                title = payload.title,
                text = payload.text,
                url = payload.url,
                quality = qualityWireValue,
                start = true
            )
            when (res) {
                is RemoteResult.Success -> {
                    if (res.data.video && qualityWireValue == null) {
                        _state.value = ShareSheetState.NeedsVideoQuality(computer)
                    } else {
                        desktopRepository.refreshNow()
                        _state.value = ShareSheetState.Completed(computer.name)
                    }
                }
                RemoteResult.NotPaired -> _state.value = ShareSheetState.Failed("Computer unpaired this phone")
                RemoteResult.BusyNoAnswer -> _state.value = ShareSheetState.Failed("DDM is busy or closing")
                is RemoteResult.HttpError -> _state.value = ShareSheetState.Failed(res.message)
                is RemoteResult.NetworkError -> _state.value = ShareSheetState.Failed(res.message)
                else -> _state.value = ShareSheetState.Failed("Share failed")
            }
        }
    }

    fun submitQualityChoice(computer: PairedComputerEntity, quality: VideoQualityOption) {
        val payload = activePayload ?: return
        sendToComputer(payload, computer, quality.wireValue, rememberChoice = false)
    }

    private fun extractFirstUrl(text: String): String? {
        val regex = Regex("""(https?://\S+|magnet:\?xt=\S+)""", RegexOption.IGNORE_CASE)
        return regex.find(text)?.value
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return ShareSheetViewModel(
                phoneDownloadManager = container.phoneDownloadManager,
                torrentController = container.torrentController,
                desktopRepository = container.desktopRepository,
                remoteClient = container.remoteClient,
                settingsRepository = container.settingsRepository
            ) as T
        }
    }
}
