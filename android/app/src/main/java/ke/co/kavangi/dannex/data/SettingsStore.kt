package ke.co.kavangi.dannex.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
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

/**
 * The settings in a DataStore file. Each field has its key for good: an app updated from an
 * older version reads what it had (the keys up to 2.3 are the same) and the defaults for the
 * rest. [read] and [write] are each other's inverse (SettingsStoreTest), and every change goes
 * through [update], read and written in one edit.
 */
class SettingsStore(private val context: Context, scope: CoroutineScope) {

    internal object K {
        val folderUri = stringPreferencesKey("folder_uri")
        val folderLabel = stringPreferencesKey("folder_label")
        val sortByKind = booleanPreferencesKey("sort_by_kind")
        val kindFolders = stringPreferencesKey("kind_folders")
        val askFolder = booleanPreferencesKey("ask_folder")
        val duplicates = stringPreferencesKey("duplicates")
        val minFree = intPreferencesKey("min_free_mb")
        val keepPartials = booleanPreferencesKey("keep_partials")
        val connections = intPreferencesKey("connections")
        val filesAtOnce = intPreferencesKey("files_at_once")
        val speedLimit = intPreferencesKey("speed_limit")
        val limitOn = booleanPreferencesKey("limit_schedule_on")
        val limitStart = intPreferencesKey("limit_start")
        val limitEnd = intPreferencesKey("limit_end")
        val limitDays = intPreferencesKey("limit_days")
        val limitKbps = intPreferencesKey("limit_scheduled_kbps")
        val scheduleOn = booleanPreferencesKey("schedule_on")
        val scheduleStart = intPreferencesKey("schedule_start")
        val scheduleEnd = intPreferencesKey("schedule_end")
        val scheduleDays = intPreferencesKey("schedule_days")
        val newQueue = intPreferencesKey("new_queue")
        val retryCount = intPreferencesKey("retry_count")
        val retryWait = intPreferencesKey("retry_wait_s")
        val wifiOnly = booleanPreferencesKey("wifi_only")
        val roaming = booleanPreferencesKey("roaming")
        val chargingForBig = booleanPreferencesKey("charging_for_big")
        val bigFileMb = intPreferencesKey("big_file_mb")
        val resumeOnNetwork = booleanPreferencesKey("resume_on_network")
        val resumeAfterReboot = booleanPreferencesKey("resume_after_reboot")
        val clipboardCatch = booleanPreferencesKey("clipboard_catch")
        val clipboardKinds = stringPreferencesKey("clipboard_kinds")
        val shareTarget = stringPreferencesKey("share_target")
        val targets = stringPreferencesKey("share_targets")
        val videoQuality = stringPreferencesKey("video_quality")
        val receivedUri = stringPreferencesKey("received_uri")
        val receivedLabel = stringPreferencesKey("received_label")
        val autoReceive = booleanPreferencesKey("auto_receive")
        val receiveAskMb = intPreferencesKey("receive_ask_mb")
        val reachAnywhere = booleanPreferencesKey("reach_anywhere")
        val torrentMobile = booleanPreferencesKey("torrent_mobile_data")
        val torrentDownload = intPreferencesKey("torrent_download_limit")
        val torrentUpload = intPreferencesKey("torrent_upload_limit")
        val torrentSeed = booleanPreferencesKey("torrent_seed")
        val seedRatio = intPreferencesKey("seed_ratio")
        val seedMinutes = intPreferencesKey("seed_minutes")
        val seedOnMobile = booleanPreferencesKey("seed_on_mobile")
        val torrentPort = intPreferencesKey("torrent_port")
        val torrentEncryption = stringPreferencesKey("torrent_encryption")
        val torrentDht = booleanPreferencesKey("torrent_dht")
        val torrentSequential = booleanPreferencesKey("torrent_sequential")
        val torrentUri = stringPreferencesKey("torrent_uri")
        val torrentLabel = stringPreferencesKey("torrent_label")
        val askedTorrentDefault = booleanPreferencesKey("asked_torrent_default")
        val wideLandscape = booleanPreferencesKey("wide_landscape")
        val gestures = booleanPreferencesKey("player_gestures")
        val seekSeconds = intPreferencesKey("seek_seconds")
        val resume = booleanPreferencesKey("resume_playback")
        val autoNext = booleanPreferencesKey("auto_next")
        val subtitleLanguage = stringPreferencesKey("subtitle_language")
        val subtitleSize = intPreferencesKey("subtitle_size")
        val subtitleColor = stringPreferencesKey("subtitle_color")
        val subtitleBox = booleanPreferencesKey("subtitle_box")
        val audioLanguage = stringPreferencesKey("audio_language")
        val playbackSpeed = intPreferencesKey("playback_speed")
        val backgroundAudio = booleanPreferencesKey("background_audio")
        val pip = booleanPreferencesKey("pip")
        val notifications = booleanPreferencesKey("notifications")
        val notifyProgress = booleanPreferencesKey("notify_progress")
        val notifyDone = booleanPreferencesKey("notify_done")
        val notifyReceived = booleanPreferencesKey("notify_received")
        val notifyFailed = booleanPreferencesKey("notify_failed")
        val notifySound = booleanPreferencesKey("notify_sound")
        val notifyVibrate = booleanPreferencesKey("notify_vibrate")
        val doneActions = stringPreferencesKey("done_actions")
        val theme = stringPreferencesKey("theme")
        val accent = stringPreferencesKey("accent")
        val compact = booleanPreferencesKey("compact")
        val motion = stringPreferencesKey("motion")
        val listSort = stringPreferencesKey("list_sort")
        val listReversed = booleanPreferencesKey("list_reversed")
        val language = stringPreferencesKey("language")
        val historyDays = intPreferencesKey("history_days")
        val checkUpdates = booleanPreferencesKey("check_updates")
        val askedBattery = booleanPreferencesKey("asked_battery")
        val askedPhone = booleanPreferencesKey("asked_phone")
        val welcomeDone = booleanPreferencesKey("welcome_done")
        val setupHidden = booleanPreferencesKey("setup_hidden")
    }

    /** The settings now (DataStore reads its file once; until then, the defaults). */
    val flow: StateFlow<Settings> =
        context.ddmSettings.data.map(::read).stateIn(scope, SharingStarted.Eagerly, Settings())

    /** The settings, read from the file if they haven't been yet. */
    suspend fun current(): Settings = read(context.ddmSettings.data.first())

    /** Once [flow] has the file's settings: what must not start under the defaults waits for this. */
    suspend fun loaded() {
        val s = current()
        flow.first { it == s || it != Settings() }
    }

    /** Change settings: [change] gets them as they are, in the same edit that writes its answer. */
    suspend fun update(change: (Settings) -> Settings) {
        context.ddmSettings.edit { p -> write(p, change(read(p))) }
    }

    /** Every setting at once (an imported file), kept within each one's range. */
    suspend fun replace(s: Settings) = update { s }

    suspend fun setFolder(uri: String, label: String) = update { it.copy(folderUri = uri, folderLabel = label) }
    suspend fun setConnections(v: Int) = update { it.copy(connections = v) }
    suspend fun setFilesAtOnce(v: Int) = update { it.copy(filesAtOnce = v) }
    suspend fun setWifiOnly(v: Boolean) = update { it.copy(wifiOnly = v) }
    suspend fun setSpeedLimit(kbps: Int) = update { it.copy(speedLimit = kbps) }
    suspend fun setNotifications(v: Boolean) = update { it.copy(notifications = v) }
    suspend fun setTheme(v: ThemeChoice) = update { it.copy(theme = v) }
    suspend fun setShareTarget(v: String) = update { it.copy(shareTarget = v) }
    suspend fun setVideoQuality(v: VideoQuality) = update { it.copy(videoQuality = v) }
    suspend fun setSubtitleLanguage(v: String) = update { it.copy(subtitleLanguage = v.trim().lowercase()) }
    suspend fun setBackgroundAudio(v: Boolean) = update { it.copy(backgroundAudio = v) }
    suspend fun setPictureInPicture(v: Boolean) = update { it.copy(pictureInPicture = v) }
    suspend fun setResumePlayback(v: Boolean) = update { it.copy(resumePlayback = v) }
    suspend fun setAutoNextEpisode(v: Boolean) = update { it.copy(autoNextEpisode = v) }
    suspend fun setWideLandscape(v: Boolean) = update { it.copy(wideLandscape = v) }
    suspend fun setTorrentMobileData(v: Boolean) = update { it.copy(torrentMobileData = v) }
    suspend fun setTorrentUploadLimit(kbps: Int) = update { it.copy(torrentUploadLimit = kbps) }
    suspend fun setTorrentSeed(v: Boolean) = update { it.copy(torrentSeed = v) }
    suspend fun setAskedTorrentDefault() = update { it.copy(askedTorrentDefault = true) }
    suspend fun setAskedBattery() = update { it.copy(askedBattery = true) }
    suspend fun setAskedPhone() = update { it.copy(askedPhone = true) }
    suspend fun setCheckUpdates(v: Boolean) = update { it.copy(checkUpdates = v) }
    suspend fun setWelcomeDone() = update { it.copy(welcomeDone = true) }
    suspend fun setSetupHidden(v: Boolean) = update { it.copy(setupHidden = v) }
    suspend fun setAskFolder(v: Boolean) = update { it.copy(askFolder = v) }
    suspend fun setSchedule(on: Boolean, start: Int, end: Int, days: Int? = null) =
        update { it.copy(scheduleOn = on, scheduleStart = start, scheduleEnd = end, scheduleDays = days ?: it.scheduleDays) }

    suspend fun setReceived(uri: String, label: String) = update { it.copy(receivedUri = uri, receivedLabel = label) }

    /** The folder for [kind] (`video`, `music`, …); an empty [uri] goes back to the default. */
    suspend fun setKindFolder(kind: String, uri: String, label: String) = update {
        it.copy(kindFolders = if (uri.isEmpty()) it.kindFolders - kind else it.kindFolders + (kind to (uri to label)))
    }

    /** Remember where shared [kind] goes ([ShareTarget.ASK]: ask again). */
    suspend fun setTargetFor(kind: String, target: String) = update {
        it.copy(targets = it.targets + (kind to target), shareTarget = if (kind == ShareTarget.KIND_LINK) target else it.shareTarget)
    }

    companion object {
        private inline fun <reified E : Enum<E>> enumOf(v: String?, default: E): E =
            v?.let { s -> enumValues<E>().firstOrNull { it.name == s } } ?: default

        private fun pairs(v: String?, sep: Char, kv: Char): Map<String, String> =
            (v ?: "").split(sep).mapNotNull { e -> e.split(kv, limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap()

        internal fun kindFolders(v: String?): Map<String, Pair<String, String>> =
            (v ?: "").split('\n').mapNotNull { line ->
                val parts = line.split('\t')
                if (parts.size == 3) parts[0] to (parts[1] to parts[2]) else null
            }.toMap()

        private fun minute(v: Int?, default: Int) = (v ?: default).coerceIn(0, 24 * 60 - 1)

        /** The settings in [p], each within its range (a hand-edited or imported value too). */
        fun read(p: Preferences): Settings {
            val d = Settings()
            return Settings(
                folderUri = p[K.folderUri] ?: "",
                folderLabel = p[K.folderLabel] ?: "",
                sortByKind = p[K.sortByKind] ?: d.sortByKind,
                kindFolders = kindFolders(p[K.kindFolders]),
                askFolder = p[K.askFolder] ?: false,
                duplicates = enumOf(p[K.duplicates], d.duplicates),
                minFreeMb = (p[K.minFree] ?: d.minFreeMb).coerceIn(0, 100_000),
                keepPartials = p[K.keepPartials] ?: d.keepPartials,
                connections = (p[K.connections] ?: d.connections).coerceIn(1, Settings.MAX_CONNECTIONS),
                filesAtOnce = (p[K.filesAtOnce] ?: d.filesAtOnce).coerceIn(1, Settings.MAX_FILES_AT_ONCE),
                speedLimit = (p[K.speedLimit] ?: 0).coerceAtLeast(0),
                limitScheduleOn = p[K.limitOn] ?: false,
                limitStart = minute(p[K.limitStart], d.limitStart),
                limitEnd = minute(p[K.limitEnd], d.limitEnd),
                limitDays = (p[K.limitDays] ?: d.limitDays) and Days.ALL,
                limitScheduledKbps = (p[K.limitKbps] ?: d.limitScheduledKbps).coerceAtLeast(0),
                scheduleOn = p[K.scheduleOn] ?: false,
                scheduleStart = minute(p[K.scheduleStart], d.scheduleStart),
                scheduleEnd = minute(p[K.scheduleEnd], d.scheduleEnd),
                scheduleDays = (p[K.scheduleDays] ?: d.scheduleDays) and Days.ALL,
                newQueue = (p[K.newQueue] ?: d.newQueue).coerceAtLeast(0),
                retryCount = (p[K.retryCount] ?: d.retryCount).coerceIn(0, Settings.MAX_RETRIES),
                retryWaitSeconds = (p[K.retryWait] ?: 0).coerceIn(0, 3600),
                wifiOnly = p[K.wifiOnly] ?: d.wifiOnly,
                roaming = p[K.roaming] ?: d.roaming,
                chargingForBig = p[K.chargingForBig] ?: d.chargingForBig,
                bigFileMb = (p[K.bigFileMb] ?: d.bigFileMb).coerceIn(1, 1_000_000),
                resumeOnNetwork = p[K.resumeOnNetwork] ?: d.resumeOnNetwork,
                resumeAfterReboot = p[K.resumeAfterReboot] ?: d.resumeAfterReboot,
                clipboardCatch = p[K.clipboardCatch] ?: d.clipboardCatch,
                clipboardKinds = p[K.clipboardKinds]?.split(',')?.filter { it in ClipKinds.ALL }?.toSet() ?: d.clipboardKinds,
                shareTarget = p[K.shareTarget] ?: ShareTarget.ASK,
                targets = pairs(p[K.targets], ';', '='),
                videoQuality = VideoQuality.of(p[K.videoQuality]),
                receivedUri = p[K.receivedUri] ?: "",
                receivedLabel = p[K.receivedLabel] ?: "",
                autoReceive = p[K.autoReceive] ?: d.autoReceive,
                receiveAskMb = (p[K.receiveAskMb] ?: 0).coerceIn(0, 1_000_000),
                reachAnywhere = p[K.reachAnywhere] ?: d.reachAnywhere,
                torrentMobileData = p[K.torrentMobile] ?: false,
                torrentDownloadLimit = (p[K.torrentDownload] ?: 0).coerceAtLeast(0),
                torrentUploadLimit = (p[K.torrentUpload] ?: 0).coerceAtLeast(0),
                torrentSeed = p[K.torrentSeed] ?: false,
                seedRatio = (p[K.seedRatio] ?: 0).coerceIn(0, 10_000),
                seedMinutes = (p[K.seedMinutes] ?: 0).coerceIn(0, 100_000),
                seedOnMobile = p[K.seedOnMobile] ?: false,
                torrentPort = (p[K.torrentPort] ?: 0).let { if (it in 1024..65535) it else 0 },
                torrentEncryption = enumOf(p[K.torrentEncryption], d.torrentEncryption),
                torrentDht = p[K.torrentDht] ?: d.torrentDht,
                torrentSequential = p[K.torrentSequential] ?: false,
                torrentUri = p[K.torrentUri] ?: "",
                torrentLabel = p[K.torrentLabel] ?: "",
                askedTorrentDefault = p[K.askedTorrentDefault] ?: false,
                wideLandscape = p[K.wideLandscape] ?: false,
                playerGestures = p[K.gestures] ?: d.playerGestures,
                seekSeconds = (p[K.seekSeconds] ?: d.seekSeconds).coerceIn(5, 60),
                resumePlayback = p[K.resume] ?: true,
                autoNextEpisode = p[K.autoNext] ?: true,
                subtitleLanguage = p[K.subtitleLanguage] ?: "",
                subtitleSize = (p[K.subtitleSize] ?: 100).coerceIn(50, 300),
                subtitleColor = enumOf(p[K.subtitleColor], d.subtitleColor),
                subtitleBox = p[K.subtitleBox] ?: false,
                audioLanguage = p[K.audioLanguage] ?: "",
                playbackSpeed = (p[K.playbackSpeed] ?: 100).coerceIn(25, 400),
                backgroundAudio = p[K.backgroundAudio] ?: true,
                pictureInPicture = p[K.pip] ?: true,
                notifications = p[K.notifications] ?: true,
                notifyProgress = p[K.notifyProgress] ?: true,
                notifyDone = p[K.notifyDone] ?: true,
                notifyReceived = p[K.notifyReceived] ?: true,
                notifyFailed = p[K.notifyFailed] ?: true,
                notifySound = p[K.notifySound] ?: true,
                notifyVibrate = p[K.notifyVibrate] ?: true,
                doneActions = enumOf(p[K.doneActions], d.doneActions),
                theme = enumOf(p[K.theme], ThemeChoice.SYSTEM),
                accent = enumOf(p[K.accent], d.accent),
                compact = p[K.compact] ?: false,
                motion = enumOf(p[K.motion], d.motion),
                listSort = enumOf(p[K.listSort], d.listSort),
                listReversed = p[K.listReversed] ?: false,
                language = p[K.language] ?: "",
                historyDays = (p[K.historyDays] ?: 0).coerceIn(0, 3650),
                checkUpdates = p[K.checkUpdates] ?: true,
                askedBattery = p[K.askedBattery] ?: false,
                askedPhone = p[K.askedPhone] ?: false,
                welcomeDone = p[K.welcomeDone] ?: false,
                setupHidden = p[K.setupHidden] ?: false,
            )
        }

        /** Every field of [s] into [p], each within its range. */
        fun write(p: MutablePreferences, s0: Settings) {
            // Kept within range the way read() keeps them, so a write reads back the same.
            val s = read(preferencesOf(s0))
            p.writeAll(s)
        }

        private fun preferencesOf(s: Settings): Preferences =
            androidx.datastore.preferences.core.mutablePreferencesOf().apply { writeAll(s) }

        private fun MutablePreferences.writeAll(s: Settings) {
            val p = this
            p[K.folderUri] = s.folderUri
            p[K.folderLabel] = s.folderLabel
            p[K.sortByKind] = s.sortByKind
            p[K.kindFolders] = s.kindFolders.entries.joinToString("\n") { "${it.key}\t${it.value.first}\t${it.value.second}" }
            p[K.askFolder] = s.askFolder
            p[K.duplicates] = s.duplicates.name
            p[K.minFree] = s.minFreeMb
            p[K.keepPartials] = s.keepPartials
            p[K.connections] = s.connections
            p[K.filesAtOnce] = s.filesAtOnce
            p[K.speedLimit] = s.speedLimit
            p[K.limitOn] = s.limitScheduleOn
            p[K.limitStart] = s.limitStart
            p[K.limitEnd] = s.limitEnd
            p[K.limitDays] = s.limitDays
            p[K.limitKbps] = s.limitScheduledKbps
            p[K.scheduleOn] = s.scheduleOn
            p[K.scheduleStart] = s.scheduleStart
            p[K.scheduleEnd] = s.scheduleEnd
            p[K.scheduleDays] = s.scheduleDays
            p[K.newQueue] = s.newQueue
            p[K.retryCount] = s.retryCount
            p[K.retryWait] = s.retryWaitSeconds
            p[K.wifiOnly] = s.wifiOnly
            p[K.roaming] = s.roaming
            p[K.chargingForBig] = s.chargingForBig
            p[K.bigFileMb] = s.bigFileMb
            p[K.resumeOnNetwork] = s.resumeOnNetwork
            p[K.resumeAfterReboot] = s.resumeAfterReboot
            p[K.clipboardCatch] = s.clipboardCatch
            p[K.clipboardKinds] = s.clipboardKinds.sorted().joinToString(",")
            p[K.shareTarget] = s.shareTarget
            p[K.targets] = s.targets.entries.joinToString(";") { "${it.key}=${it.value}" }
            p[K.videoQuality] = s.videoQuality.wire
            p[K.receivedUri] = s.receivedUri
            p[K.receivedLabel] = s.receivedLabel
            p[K.autoReceive] = s.autoReceive
            p[K.receiveAskMb] = s.receiveAskMb
            p[K.reachAnywhere] = s.reachAnywhere
            p[K.torrentMobile] = s.torrentMobileData
            p[K.torrentDownload] = s.torrentDownloadLimit
            p[K.torrentUpload] = s.torrentUploadLimit
            p[K.torrentSeed] = s.torrentSeed
            p[K.seedRatio] = s.seedRatio
            p[K.seedMinutes] = s.seedMinutes
            p[K.seedOnMobile] = s.seedOnMobile
            p[K.torrentPort] = s.torrentPort
            p[K.torrentEncryption] = s.torrentEncryption.name
            p[K.torrentDht] = s.torrentDht
            p[K.torrentSequential] = s.torrentSequential
            p[K.torrentUri] = s.torrentUri
            p[K.torrentLabel] = s.torrentLabel
            p[K.askedTorrentDefault] = s.askedTorrentDefault
            p[K.wideLandscape] = s.wideLandscape
            p[K.gestures] = s.playerGestures
            p[K.seekSeconds] = s.seekSeconds
            p[K.resume] = s.resumePlayback
            p[K.autoNext] = s.autoNextEpisode
            p[K.subtitleLanguage] = s.subtitleLanguage
            p[K.subtitleSize] = s.subtitleSize
            p[K.subtitleColor] = s.subtitleColor.name
            p[K.subtitleBox] = s.subtitleBox
            p[K.audioLanguage] = s.audioLanguage
            p[K.playbackSpeed] = s.playbackSpeed
            p[K.backgroundAudio] = s.backgroundAudio
            p[K.pip] = s.pictureInPicture
            p[K.notifications] = s.notifications
            p[K.notifyProgress] = s.notifyProgress
            p[K.notifyDone] = s.notifyDone
            p[K.notifyReceived] = s.notifyReceived
            p[K.notifyFailed] = s.notifyFailed
            p[K.notifySound] = s.notifySound
            p[K.notifyVibrate] = s.notifyVibrate
            p[K.doneActions] = s.doneActions.name
            p[K.theme] = s.theme.name
            p[K.accent] = s.accent.name
            p[K.compact] = s.compact
            p[K.motion] = s.motion.name
            p[K.listSort] = s.listSort.name
            p[K.listReversed] = s.listReversed
            p[K.language] = s.language
            p[K.historyDays] = s.historyDays
            p[K.checkUpdates] = s.checkUpdates
            p[K.askedBattery] = s.askedBattery
            p[K.askedPhone] = s.askedPhone
            p[K.welcomeDone] = s.welcomeDone
            p[K.setupHidden] = s.setupHidden
        }
    }
}
