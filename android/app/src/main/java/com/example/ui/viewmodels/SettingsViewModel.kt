package com.example.ui.viewmodels

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.example.AppContainer
import com.example.data.DdmSettings
import com.example.data.PairedComputerEntity
import com.example.data.SettingsRepository
import com.example.remote.DesktopRepository
import com.example.remote.VideoQualityOption
import com.example.ui.theme.ThemePreference
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class SettingsUiState(
    val settings: DdmSettings = DdmSettings(),
    val pairedComputers: List<PairedComputerEntity> = emptyList()
)

class SettingsViewModel(
    private val settingsRepository: SettingsRepository,
    private val desktopRepository: DesktopRepository
) : ViewModel() {

    val uiState: StateFlow<SettingsUiState> = combine(
        settingsRepository.settingsFlow,
        desktopRepository.pairedComputers
    ) { settings, computers ->
        SettingsUiState(settings = settings, pairedComputers = computers)
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000L), SettingsUiState())

    fun setDownloadFolder(uri: String, label: String) = viewModelScope.launch {
        settingsRepository.setDownloadFolder(uri, label)
    }

    fun setConnectionsPerFile(value: Int) = viewModelScope.launch {
        settingsRepository.setConnectionsPerFile(value)
    }

    fun setMaxConcurrentFiles(value: Int) = viewModelScope.launch {
        settingsRepository.setMaxConcurrentFiles(value)
    }

    fun setWifiOnly(enabled: Boolean) = viewModelScope.launch {
        settingsRepository.setWifiOnly(enabled)
    }

    fun setSpeedLimitKbps(kbps: Int) = viewModelScope.launch {
        settingsRepository.setSpeedLimitKbps(kbps)
    }

    fun setNotificationsEnabled(enabled: Boolean) = viewModelScope.launch {
        settingsRepository.setNotificationsEnabled(enabled)
    }

    fun setTheme(theme: ThemePreference) = viewModelScope.launch {
        settingsRepository.setTheme(theme)
    }

    fun setDefaultShareTarget(target: String) = viewModelScope.launch {
        settingsRepository.setDefaultShareTarget(target)
    }

    fun setDefaultVideoQuality(quality: VideoQualityOption) = viewModelScope.launch {
        settingsRepository.setDefaultVideoQuality(quality)
    }

    fun setPreferredSubtitleLanguage(lang: String) = viewModelScope.launch {
        settingsRepository.setPreferredSubtitleLanguage(lang)
    }

    fun setTorrentAllowMobileData(allow: Boolean) = viewModelScope.launch {
        settingsRepository.setTorrentAllowMobileData(allow)
    }

    fun setTorrentUploadLimitKbps(kbps: Int) = viewModelScope.launch {
        settingsRepository.setTorrentUploadLimitKbps(kbps)
    }

    fun setTorrentSeedAfterDone(seed: Boolean) = viewModelScope.launch {
        settingsRepository.setTorrentSeedAfterDone(seed)
    }

    fun renameComputer(id: String, name: String) = viewModelScope.launch {
        desktopRepository.renameComputer(id, name)
    }

    fun unpairComputer(computer: PairedComputerEntity) = viewModelScope.launch {
        desktopRepository.unpairComputer(computer)
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return SettingsViewModel(
                settingsRepository = container.settingsRepository,
                desktopRepository = container.desktopRepository
            ) as T
        }
    }
}
