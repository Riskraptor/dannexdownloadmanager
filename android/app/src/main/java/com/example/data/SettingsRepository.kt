package com.example.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.example.remote.VideoQualityOption
import com.example.ui.theme.ThemePreference
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

private val Context.ddmDataStore: DataStore<Preferences> by preferencesDataStore(name = "ddm_settings")

data class DdmSettings(
    val downloadFolderUri: String = "",
    val downloadFolderLabel: String = "",
    val connectionsPerFile: Int = 4,
    val maxConcurrentFiles: Int = 2,
    val wifiOnly: Boolean = true,
    val speedLimitKbps: Int = 0,
    val notificationsEnabled: Boolean = true,
    val theme: ThemePreference = ThemePreference.SYSTEM,
    val defaultShareTarget: String = SHARE_TARGET_ASK,
    val defaultVideoQuality: VideoQualityOption = VideoQualityOption.ASK,
    val preferredSubtitleLanguage: String = "en",
    val torrentAllowMobileData: Boolean = false,
    val torrentUploadLimitKbps: Int = 0,
    val torrentSeedAfterDone: Boolean = false
) {
    companion object {
        const val SHARE_TARGET_ASK = "ask"
        const val SHARE_TARGET_PHONE = "phone"
    }
}

class SettingsRepository(private val context: Context) {

    private object Keys {
        val DOWNLOAD_FOLDER_URI = stringPreferencesKey("download_folder_uri")
        val DOWNLOAD_FOLDER_LABEL = stringPreferencesKey("download_folder_label")
        val CONNECTIONS_PER_FILE = intPreferencesKey("connections_per_file")
        val MAX_CONCURRENT_FILES = intPreferencesKey("max_concurrent_files")
        val WIFI_ONLY = booleanPreferencesKey("wifi_only")
        val SPEED_LIMIT_KBPS = intPreferencesKey("speed_limit_kbps")
        val NOTIFICATIONS_ENABLED = booleanPreferencesKey("notifications_enabled")
        val THEME = stringPreferencesKey("theme")
        val DEFAULT_SHARE_TARGET = stringPreferencesKey("default_share_target")
        val DEFAULT_VIDEO_QUALITY = stringPreferencesKey("default_video_quality")
        val PREFERRED_SUBTITLE_LANG = stringPreferencesKey("preferred_subtitle_lang")
        val TORRENT_ALLOW_MOBILE = booleanPreferencesKey("torrent_allow_mobile")
        val TORRENT_UPLOAD_LIMIT_KBPS = intPreferencesKey("torrent_upload_limit_kbps")
        val TORRENT_SEED_AFTER_DONE = booleanPreferencesKey("torrent_seed_after_done")
    }

    val settingsFlow: Flow<DdmSettings> = context.ddmDataStore.data.map { prefs ->
        DdmSettings(
            downloadFolderUri = prefs[Keys.DOWNLOAD_FOLDER_URI] ?: "",
            downloadFolderLabel = prefs[Keys.DOWNLOAD_FOLDER_LABEL] ?: "",
            connectionsPerFile = (prefs[Keys.CONNECTIONS_PER_FILE] ?: 4).coerceIn(1, 8),
            maxConcurrentFiles = (prefs[Keys.MAX_CONCURRENT_FILES] ?: 2).coerceIn(1, 5),
            wifiOnly = prefs[Keys.WIFI_ONLY] ?: true,
            speedLimitKbps = (prefs[Keys.SPEED_LIMIT_KBPS] ?: 0).coerceAtLeast(0),
            notificationsEnabled = prefs[Keys.NOTIFICATIONS_ENABLED] ?: true,
            theme = prefs[Keys.THEME]?.let { name ->
                runCatching { ThemePreference.valueOf(name) }.getOrNull()
            } ?: ThemePreference.SYSTEM,
            defaultShareTarget = prefs[Keys.DEFAULT_SHARE_TARGET] ?: DdmSettings.SHARE_TARGET_ASK,
            defaultVideoQuality = prefs[Keys.DEFAULT_VIDEO_QUALITY]?.let { wire ->
                VideoQualityOption.entries.firstOrNull { it.wireValue == wire }
            } ?: VideoQualityOption.ASK,
            preferredSubtitleLanguage = prefs[Keys.PREFERRED_SUBTITLE_LANG] ?: "en",
            torrentAllowMobileData = prefs[Keys.TORRENT_ALLOW_MOBILE] ?: false,
            torrentUploadLimitKbps = (prefs[Keys.TORRENT_UPLOAD_LIMIT_KBPS] ?: 0).coerceAtLeast(0),
            torrentSeedAfterDone = prefs[Keys.TORRENT_SEED_AFTER_DONE] ?: false
        )
    }

    suspend fun setDownloadFolder(uri: String, label: String) {
        context.ddmDataStore.edit {
            it[Keys.DOWNLOAD_FOLDER_URI] = uri
            it[Keys.DOWNLOAD_FOLDER_LABEL] = label
        }
    }

    suspend fun setConnectionsPerFile(value: Int) {
        context.ddmDataStore.edit { it[Keys.CONNECTIONS_PER_FILE] = value.coerceIn(1, 8) }
    }

    suspend fun setMaxConcurrentFiles(value: Int) {
        context.ddmDataStore.edit { it[Keys.MAX_CONCURRENT_FILES] = value.coerceIn(1, 5) }
    }

    suspend fun setWifiOnly(enabled: Boolean) {
        context.ddmDataStore.edit { it[Keys.WIFI_ONLY] = enabled }
    }

    suspend fun setSpeedLimitKbps(kbps: Int) {
        context.ddmDataStore.edit { it[Keys.SPEED_LIMIT_KBPS] = kbps.coerceAtLeast(0) }
    }

    suspend fun setNotificationsEnabled(enabled: Boolean) {
        context.ddmDataStore.edit { it[Keys.NOTIFICATIONS_ENABLED] = enabled }
    }

    suspend fun setTheme(theme: ThemePreference) {
        context.ddmDataStore.edit { it[Keys.THEME] = theme.name }
    }

    suspend fun setDefaultShareTarget(target: String) {
        context.ddmDataStore.edit { it[Keys.DEFAULT_SHARE_TARGET] = target }
    }

    suspend fun setDefaultVideoQuality(quality: VideoQualityOption) {
        context.ddmDataStore.edit { it[Keys.DEFAULT_VIDEO_QUALITY] = quality.wireValue }
    }

    suspend fun setPreferredSubtitleLanguage(lang: String) {
        context.ddmDataStore.edit { it[Keys.PREFERRED_SUBTITLE_LANG] = lang.trim().lowercase() }
    }

    suspend fun setTorrentAllowMobileData(allow: Boolean) {
        context.ddmDataStore.edit { it[Keys.TORRENT_ALLOW_MOBILE] = allow }
    }

    suspend fun setTorrentUploadLimitKbps(kbps: Int) {
        context.ddmDataStore.edit { it[Keys.TORRENT_UPLOAD_LIMIT_KBPS] = kbps.coerceAtLeast(0) }
    }

    suspend fun setTorrentSeedAfterDone(seed: Boolean) {
        context.ddmDataStore.edit { it[Keys.TORRENT_SEED_AFTER_DONE] = seed }
    }
}
