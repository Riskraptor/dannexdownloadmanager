package ke.co.kavangi.dannex.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

private val Context.ddmSettings: DataStore<Preferences> by preferencesDataStore(name = "settings")

enum class ThemeChoice { SYSTEM, LIGHT, DARK }

/** Where a shared link goes without asking. */
object ShareTarget {
    const val ASK = "ask"
    const val PHONE = "phone"
    // Otherwise a paired computer's id (its authority's SHA-256).

    /** What is shared, each kind with its own remembered place. */
    const val KIND_LINK = "link"
    const val KIND_VIDEO = "video"
    const val KIND_TORRENT = "torrent"
    const val KIND_FILES = "files"
}

/** The quality a shared video page is downloaded in, as the desktop names them. */
enum class VideoQuality(val wire: String) {
    ASK(""), BEST("best"), Q1080("1080"), Q720("720"), Q480("480"), MP3("mp3"), AUDIO("audio"), ON_COMPUTER("ask");

    companion object {
        fun of(wire: String?) = entries.firstOrNull { it.wire == wire } ?: ASK
    }
}

/** Every setting, with its default. */
data class Settings(
    /** A folder chosen in Settings (a document tree's address); empty: Download/DDM. */
    val folderUri: String = "",
    val folderLabel: String = "",
    val connections: Int = 4,
    val filesAtOnce: Int = 2,
    val wifiOnly: Boolean = true,
    /** KB/s; 0: no limit. */
    val speedLimit: Int = 0,
    val notifications: Boolean = true,
    val theme: ThemeChoice = ThemeChoice.SYSTEM,
    val shareTarget: String = ShareTarget.ASK,
    val videoQuality: VideoQuality = VideoQuality.ASK,
    /** The subtitles' language chosen first (ISO 639-1); empty: the phone's. */
    val subtitleLanguage: String = "",
    val backgroundAudio: Boolean = true,
    val pictureInPicture: Boolean = true,
    val resumePlayback: Boolean = true,
    val autoNextEpisode: Boolean = true,
    /** A wide video turns the player to landscape once (off: the player turns with the phone only). */
    val wideLandscape: Boolean = false,
    /** Torrents may use mobile data (off: they wait for Wi-Fi, and listen on no port meanwhile). */
    val torrentMobileData: Boolean = false,
    /** KB/s; 0: no limit. */
    val torrentUploadLimit: Int = 0,
    /** Keep sharing a torrent after it is complete (off: it stops once complete). */
    val torrentSeed: Boolean = false,
    /** Settings shows whether DDM opens magnet links; asked once at the first start. */
    val askedTorrentDefault: Boolean = false,
    /** Where each kind of shared thing goes without asking (`ShareTarget.KIND_*` to a target). */
    val targets: Map<String, String> = emptyMap(),
    /** Battery optimisation was asked about once (with its reason). */
    val askedBattery: Boolean = false,
    /** Notifications and the Download folder were asked for, at the first download on the phone. */
    val askedPhone: Boolean = false,
    /** Look for a new version of the app on DDM's releases page, once a day. */
    val checkUpdates: Boolean = true,
    /** Where files the computers send go (a document tree's address); empty: as phone downloads. */
    val receivedUri: String = "",
    val receivedLabel: String = "",
    /** Folders per kind of file (`video`, `music`, `apps`): address and name; absent: the downloads' folder. */
    val kindFolders: Map<String, Pair<String, String>> = emptyMap(),
    /** Ask where to save each download added on the phone. */
    val askFolder: Boolean = false,
    /** Downloads on the phone run only from [scheduleStart] until [scheduleEnd] (minutes of the day). */
    val scheduleOn: Boolean = false,
    val scheduleStart: Int = 60,
    val scheduleEnd: Int = 7 * 60,
    /** The first start's welcome was answered (pair, or skip for now). */
    val welcomeDone: Boolean = false,
    /** The Phone tab's card to finish setting up (pairing) was hidden. */
    val setupHidden: Boolean = false,
) {
    /** Where a shared [kind] goes: its remembered place, else ask. */
    fun targetFor(kind: String): String = targets[kind] ?: if (kind == ShareTarget.KIND_LINK) shareTarget else ShareTarget.ASK

    companion object {
        const val MAX_CONNECTIONS = 16
        const val MAX_FILES_AT_ONCE = 6
    }
}

class SettingsStore(private val context: Context, scope: CoroutineScope) {

    private object K {
        val folderUri = stringPreferencesKey("folder_uri")
        val folderLabel = stringPreferencesKey("folder_label")
        val connections = intPreferencesKey("connections")
        val filesAtOnce = intPreferencesKey("files_at_once")
        val wifiOnly = booleanPreferencesKey("wifi_only")
        val speedLimit = intPreferencesKey("speed_limit")
        val notifications = booleanPreferencesKey("notifications")
        val theme = stringPreferencesKey("theme")
        val shareTarget = stringPreferencesKey("share_target")
        val videoQuality = stringPreferencesKey("video_quality")
        val subtitleLanguage = stringPreferencesKey("subtitle_language")
        val backgroundAudio = booleanPreferencesKey("background_audio")
        val pip = booleanPreferencesKey("pip")
        val resume = booleanPreferencesKey("resume_playback")
        val autoNext = booleanPreferencesKey("auto_next")
        val wideLandscape = booleanPreferencesKey("wide_landscape")
        val torrentMobile = booleanPreferencesKey("torrent_mobile_data")
        val torrentUpload = intPreferencesKey("torrent_upload_limit")
        val torrentSeed = booleanPreferencesKey("torrent_seed")
        val askedTorrentDefault = booleanPreferencesKey("asked_torrent_default")
        val targets = stringPreferencesKey("share_targets")
        val askedBattery = booleanPreferencesKey("asked_battery")
        val askedPhone = booleanPreferencesKey("asked_phone")
        val checkUpdates = booleanPreferencesKey("check_updates")
        val receivedUri = stringPreferencesKey("received_uri")
        val receivedLabel = stringPreferencesKey("received_label")
        val kindFolders = stringPreferencesKey("kind_folders")
        val askFolder = booleanPreferencesKey("ask_folder")
        val scheduleOn = booleanPreferencesKey("schedule_on")
        val scheduleStart = intPreferencesKey("schedule_start")
        val scheduleEnd = intPreferencesKey("schedule_end")
        val welcomeDone = booleanPreferencesKey("welcome_done")
        val setupHidden = booleanPreferencesKey("setup_hidden")
    }

    private fun read(p: Preferences) = Settings(
        folderUri = p[K.folderUri] ?: "",
        folderLabel = p[K.folderLabel] ?: "",
        connections = (p[K.connections] ?: 4).coerceIn(1, Settings.MAX_CONNECTIONS),
        filesAtOnce = (p[K.filesAtOnce] ?: 2).coerceIn(1, Settings.MAX_FILES_AT_ONCE),
        wifiOnly = p[K.wifiOnly] ?: true,
        speedLimit = (p[K.speedLimit] ?: 0).coerceAtLeast(0),
        notifications = p[K.notifications] ?: true,
        theme = p[K.theme]?.let { runCatching { ThemeChoice.valueOf(it) }.getOrNull() } ?: ThemeChoice.SYSTEM,
        shareTarget = p[K.shareTarget] ?: ShareTarget.ASK,
        videoQuality = VideoQuality.of(p[K.videoQuality]),
        subtitleLanguage = p[K.subtitleLanguage] ?: "",
        backgroundAudio = p[K.backgroundAudio] ?: true,
        pictureInPicture = p[K.pip] ?: true,
        resumePlayback = p[K.resume] ?: true,
        autoNextEpisode = p[K.autoNext] ?: true,
        wideLandscape = p[K.wideLandscape] ?: false,
        torrentMobileData = p[K.torrentMobile] ?: false,
        torrentUploadLimit = (p[K.torrentUpload] ?: 0).coerceAtLeast(0),
        torrentSeed = p[K.torrentSeed] ?: false,
        askedTorrentDefault = p[K.askedTorrentDefault] ?: false,
        targets = (p[K.targets] ?: "").split(';').mapNotNull { e -> e.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap(),
        askedBattery = p[K.askedBattery] ?: false,
        askedPhone = p[K.askedPhone] ?: false,
        checkUpdates = p[K.checkUpdates] ?: true,
        receivedUri = p[K.receivedUri] ?: "",
        receivedLabel = p[K.receivedLabel] ?: "",
        kindFolders = (p[K.kindFolders] ?: "").split('\n').mapNotNull { line ->
            val parts = line.split('\t')
            if (parts.size == 3) parts[0] to (parts[1] to parts[2]) else null
        }.toMap(),
        askFolder = p[K.askFolder] ?: false,
        scheduleOn = p[K.scheduleOn] ?: false,
        scheduleStart = p[K.scheduleStart] ?: 60,
        scheduleEnd = p[K.scheduleEnd] ?: (7 * 60),
        welcomeDone = p[K.welcomeDone] ?: false,
        setupHidden = p[K.setupHidden] ?: false,
    )

    /** The settings now (DataStore reads its file once; until then, the defaults). */
    val flow: StateFlow<Settings> =
        context.ddmSettings.data.map(::read).stateIn(scope, SharingStarted.Eagerly, Settings())

    /** The settings, read from the file if they haven't been yet. */
    suspend fun current(): Settings = read(context.ddmSettings.data.first())

    private suspend fun <T> set(key: Preferences.Key<T>, value: T) {
        context.ddmSettings.edit { it[key] = value }
    }

    suspend fun setFolder(uri: String, label: String) = context.ddmSettings.edit {
        it[K.folderUri] = uri
        it[K.folderLabel] = label
    }

    suspend fun setConnections(v: Int) = set(K.connections, v.coerceIn(1, Settings.MAX_CONNECTIONS))
    suspend fun setFilesAtOnce(v: Int) = set(K.filesAtOnce, v.coerceIn(1, Settings.MAX_FILES_AT_ONCE))
    suspend fun setWifiOnly(v: Boolean) = set(K.wifiOnly, v)
    suspend fun setSpeedLimit(kbps: Int) = set(K.speedLimit, kbps.coerceAtLeast(0))
    suspend fun setNotifications(v: Boolean) = set(K.notifications, v)
    suspend fun setTheme(v: ThemeChoice) = set(K.theme, v.name)
    suspend fun setShareTarget(v: String) = set(K.shareTarget, v)
    suspend fun setVideoQuality(v: VideoQuality) = set(K.videoQuality, v.wire)
    suspend fun setSubtitleLanguage(v: String) = set(K.subtitleLanguage, v.trim().lowercase())
    suspend fun setBackgroundAudio(v: Boolean) = set(K.backgroundAudio, v)
    suspend fun setPictureInPicture(v: Boolean) = set(K.pip, v)
    suspend fun setResumePlayback(v: Boolean) = set(K.resume, v)
    suspend fun setAutoNextEpisode(v: Boolean) = set(K.autoNext, v)
    suspend fun setWideLandscape(v: Boolean) = set(K.wideLandscape, v)
    suspend fun setTorrentMobileData(v: Boolean) = set(K.torrentMobile, v)
    suspend fun setTorrentUploadLimit(kbps: Int) = set(K.torrentUpload, kbps.coerceAtLeast(0))
    suspend fun setTorrentSeed(v: Boolean) = set(K.torrentSeed, v)
    suspend fun setAskedTorrentDefault() = set(K.askedTorrentDefault, true)
    suspend fun setAskedBattery() = set(K.askedBattery, true)
    suspend fun setAskedPhone() = set(K.askedPhone, true)
    suspend fun setCheckUpdates(v: Boolean) = set(K.checkUpdates, v)
    suspend fun setWelcomeDone() = set(K.welcomeDone, true)
    suspend fun setSetupHidden(v: Boolean) = set(K.setupHidden, v)
    suspend fun setAskFolder(v: Boolean) = set(K.askFolder, v)
    suspend fun setSchedule(on: Boolean, start: Int, end: Int) = context.ddmSettings.edit {
        it[K.scheduleOn] = on
        it[K.scheduleStart] = start
        it[K.scheduleEnd] = end
    }

    suspend fun setReceived(uri: String, label: String) = context.ddmSettings.edit {
        it[K.receivedUri] = uri
        it[K.receivedLabel] = label
    }

    /** The folder for [kind] (`video`, `music`, `apps`); an empty [uri] goes back to the downloads' folder. */
    suspend fun setKindFolder(kind: String, uri: String, label: String) = context.ddmSettings.edit { p ->
        val now = (p[K.kindFolders] ?: "").split('\n').mapNotNull { line ->
            val parts = line.split('\t')
            if (parts.size == 3) parts[0] to (parts[1] to parts[2]) else null
        }.toMap()
        val next = if (uri.isEmpty()) now - kind else now + (kind to (uri to label))
        p[K.kindFolders] = next.entries.joinToString("\n") { "${it.key}\t${it.value.first}\t${it.value.second}" }
    }

    /** Remember where shared [kind] goes ([ShareTarget.ASK]: ask again). */
    suspend fun setTargetFor(kind: String, target: String) = context.ddmSettings.edit { p ->
        val now = (p[K.targets] ?: "").split(';').mapNotNull { e -> e.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap()
        p[K.targets] = (now + (kind to target)).entries.joinToString(";") { "${it.key}=${it.value}" }
        if (kind == ShareTarget.KIND_LINK) p[K.shareTarget] = target
    }
}
