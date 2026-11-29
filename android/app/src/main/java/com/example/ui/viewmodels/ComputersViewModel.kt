package com.example.ui.viewmodels

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.example.AppContainer
import com.example.data.PairedComputerEntity
import com.example.data.PhoneDownloadEntity
import com.example.downloads.PhoneDownloadManager
import com.example.remote.ComputerLiveState
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.remote.RemoteResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class ComputersUiState(
    val computers: List<ComputerLiveState> = emptyList(),
    val selectedComputerId: String? = null,
    val sentDownloadsOnPhone: List<PhoneDownloadEntity> = emptyList(),
    val actionError: String? = null
) {
    val selectedState: ComputerLiveState?
        get() = computers.firstOrNull { it.computer.id == selectedComputerId } ?: computers.firstOrNull()
}

class ComputersViewModel(
    private val desktopRepository: DesktopRepository,
    private val remoteClient: DesktopRemoteClient,
    private val phoneDownloadManager: PhoneDownloadManager
) : ViewModel() {

    private val selectedIdFlow = MutableStateFlow<String?>(null)
    private val errorFlow = MutableStateFlow<String?>(null)

    val uiState: StateFlow<ComputersUiState> = combine(
        desktopRepository.liveStates,
        selectedIdFlow,
        phoneDownloadManager.downloads,
        errorFlow
    ) { liveMap, selectedId, phoneDownloads, error ->
        val list = liveMap.values.sortedByDescending { it.computer.lastSeenMs }
        val resolvedId = if (selectedId != null && liveMap.containsKey(selectedId)) {
            selectedId
        } else {
            list.firstOrNull()?.computer?.id
        }
        val sentItems = phoneDownloads.filter { it.desktopId != null && it.sentId != null }
        ComputersUiState(
            computers = list,
            selectedComputerId = resolvedId,
            sentDownloadsOnPhone = sentItems,
            actionError = error
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000L), ComputersUiState())

    fun selectComputer(id: String) {
        selectedIdFlow.value = id
    }

    fun setVisible(visible: Boolean) {
        desktopRepository.setScreenVisible(visible)
    }

    fun refreshNow() {
        desktopRepository.refreshNow()
    }

    fun clearError() {
        errorFlow.value = null
    }

    fun act(computer: PairedComputerEntity, action: String, ids: List<String>) {
        viewModelScope.launch {
            when (val res = remoteClient.act(computer, action, ids)) {
                is RemoteResult.Success -> desktopRepository.refreshNow()
                is RemoteResult.HttpError -> errorFlow.value = res.message
                is RemoteResult.NetworkError -> errorFlow.value = res.message
                else -> desktopRepository.refreshNow()
            }
        }
    }

    fun controlQueue(computer: PairedComputerEntity, queueName: String, start: Boolean) {
        viewModelScope.launch {
            remoteClient.controlQueue(computer, queueName, start)
            desktopRepository.refreshNow()
        }
    }

    fun addUrl(computer: PairedComputerEntity, url: String, startNow: Boolean) {
        viewModelScope.launch {
            when (val res = remoteClient.addUrl(computer, url.trim(), start = startNow)) {
                is RemoteResult.Success -> desktopRepository.refreshNow()
                is RemoteResult.HttpError -> errorFlow.value = res.message
                is RemoteResult.NetworkError -> errorFlow.value = res.message
                else -> desktopRepository.refreshNow()
            }
        }
    }

    fun uploadTorrent(computer: PairedComputerEntity, bytes: ByteArray, startNow: Boolean) {
        viewModelScope.launch {
            when (val res = remoteClient.uploadTorrent(computer, bytes, start = startNow)) {
                is RemoteResult.Success -> desktopRepository.refreshNow()
                is RemoteResult.PayloadTooLarge -> errorFlow.value = "10MB"
                is RemoteResult.HttpError -> errorFlow.value = res.message
                is RemoteResult.NetworkError -> errorFlow.value = res.message
                else -> desktopRepository.refreshNow()
            }
        }
    }

    fun renameComputer(computerId: String, newName: String) {
        viewModelScope.launch {
            desktopRepository.renameComputer(computerId, newName)
        }
    }

    fun unpairComputer(computer: PairedComputerEntity) {
        viewModelScope.launch {
            desktopRepository.unpairComputer(computer)
        }
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return ComputersViewModel(
                desktopRepository = container.desktopRepository,
                remoteClient = container.remoteClient,
                phoneDownloadManager = container.phoneDownloadManager
            ) as T
        }
    }
}
