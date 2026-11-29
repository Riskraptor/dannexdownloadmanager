package com.example.ui.viewmodels

import android.app.Application
import android.content.Context
import androidx.annotation.OptIn
import androidx.core.net.toUri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import com.example.AppContainer
import com.example.data.DdmSettings
import com.example.data.PhoneDownloadStatus
import com.example.data.PlaybackHistoryDao
import com.example.data.PlaybackHistoryEntity
import com.example.downloads.PhoneDownloadManager
import com.example.naming.FileTypes
import com.example.player.MediaOrigin
import com.example.player.PlayableMediaItem
import com.example.player.SidecarSubtitleFinder
import com.example.player.TorrentStreamDataSource
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.torrent.LibtorrentController
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

data class TrackOption(
    val groupIndex: Int,
    val trackIndex: Int,
    val label: String,
    val language: String,
    val selected: Boolean
)

class PlayerViewModel(
    private val application: Application,
    private val phoneDownloadManager: PhoneDownloadManager,
    private val torrentController: LibtorrentController,
    private val desktopRepository: DesktopRepository,
    private val remoteClient: DesktopRemoteClient,
    private val playbackHistoryDao: PlaybackHistoryDao,
    private val settingsFlow: StateFlow<DdmSettings>
) : ViewModel() {

    val playableItems: StateFlow<List<PlayableMediaItem>> = combine(
        phoneDownloadManager.downloads,
        torrentController.torrents,
        desktopRepository.liveStates,
        playbackHistoryDao.observeAll()
    ) { phoneDownloads, torrents, desktopStates, history ->
        val historyMap = history.associateBy { it.mediaKey }
        val result = mutableListOf<PlayableMediaItem>()

        // 1. Phone downloads (completed media files)
        for (dl in phoneDownloads) {
            if (dl.statusEnum == PhoneDownloadStatus.COMPLETED &&
                FileTypes.isPlayableMedia(dl.fileName) &&
                dl.destinationUri.isNotBlank()
            ) {
                val key = "phone:${dl.id}"
                val hist = historyMap[key]
                result += PlayableMediaItem(
                    mediaKey = key,
                    title = dl.title.ifBlank { PlayableMediaItem.cleanTitle(dl.fileName) },
                    fileName = dl.fileName,
                    uri = dl.destinationUri.toUri(),
                    origin = MediaOrigin.PHONE_DOWNLOAD,
                    localPath = dl.localPartPath.takeIf { it.isNotBlank() },
                    sizeBytes = dl.totalBytes.coerceAtLeast(dl.downloadedBytes),
                    isVideo = FileTypes.isVideoFile(dl.fileName),
                    resumePositionMs = hist?.positionMs ?: 0L,
                    durationMs = hist?.durationMs ?: 0L
                )
            }
        }

        // 2. Torrent media files (streamable while downloading!)
        for (torrent in torrents) {
            for (file in torrent.files.filter { it.isPlayableMedia && it.selected }) {
                val key = "torrent:${torrent.infoHash}:${file.index}"
                val hist = historyMap[key]
                result += PlayableMediaItem(
                    mediaKey = key,
                    title = PlayableMediaItem.cleanTitle(file.name),
                    fileName = file.name,
                    uri = TorrentStreamDataSource.buildUri(torrent.infoHash, file.index),
                    origin = MediaOrigin.TORRENT_STREAM,
                    infoHash = torrent.infoHash,
                    torrentFileIndex = file.index,
                    sizeBytes = file.sizeBytes,
                    isVideo = file.isVideo,
                    resumePositionMs = hist?.positionMs ?: 0L,
                    durationMs = hist?.durationMs ?: 0L
                )
            }
        }

        // 3. Completed media files on paired computers
        for (state in desktopStates.values) {
            val list = state.listAnswer ?: continue
            val baseUrl = remoteClient.baseUrlFor(state.computer)
            for (item in list.downloads) {
                if (item.status.equals("completed", ignoreCase = true) &&
                    FileTypes.isPlayableMedia(item.file)
                ) {
                    val key = "desktop:${state.computer.id}:${item.id}"
                    val hist = historyMap[key]
                    result += PlayableMediaItem(
                        mediaKey = key,
                        title = PlayableMediaItem.cleanTitle(item.file),
                        fileName = item.file,
                        uri = "$baseUrl/api/file/${item.id}".toUri(),
                        origin = MediaOrigin.PAIRED_COMPUTER,
                        desktopId = state.computer.id,
                        sizeBytes = item.size,
                        isVideo = FileTypes.isVideoFile(item.file),
                        resumePositionMs = hist?.positionMs ?: 0L,
                        durationMs = hist?.durationMs ?: 0L
                    )
                }
            }
        }
        result
    }.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    private val _activeItem = MutableStateFlow<PlayableMediaItem?>(null)
    val activeItem: StateFlow<PlayableMediaItem?> = _activeItem

    private val _subtitleTracks = MutableStateFlow<List<TrackOption>>(emptyList())
    val subtitleTracks: StateFlow<List<TrackOption>> = _subtitleTracks

    private val _audioTracks = MutableStateFlow<List<TrackOption>>(emptyList())
    val audioTracks: StateFlow<List<TrackOption>> = _audioTracks

    private val _playbackSpeed = MutableStateFlow(1.0f)
    val playbackSpeed: StateFlow<Float> = _playbackSpeed

    private var exoPlayer: ExoPlayer? = null
    private var lastLoadedKey: String? = null

    @OptIn(UnstableApi::class)
    fun obtainPlayerFor(mediaKey: String): ExoPlayer {
        val item = playableItems.value.firstOrNull { it.mediaKey == mediaKey }
        if (exoPlayer == null) {
            val compositeFactory = buildCompositeDataSourceFactory(item)
            exoPlayer = ExoPlayer.Builder(application)
                .setMediaSourceFactory(DefaultMediaSourceFactory(compositeFactory))
                .build()
                .apply {
                    addListener(object : androidx.media3.common.Player.Listener {
                        override fun onTracksChanged(tracks: Tracks) {
                            refreshTrackOptions(tracks)
                        }
                    })
                }
        }

        val player = exoPlayer!!
        if (item != null && lastLoadedKey != item.mediaKey) {
            lastLoadedKey = item.mediaKey
            _activeItem.value = item
            viewModelScope.launch {
                val settings = settingsFlow.first()
                val mediaItemBuilder = MediaItem.Builder()
                    .setUri(item.uri)
                    .setMediaId(item.mediaKey)

                // Attach sidecar subtitles sorted by preferred language
                val sidecars = when {
                    item.infoHash != null && item.torrentFileIndex != null -> {
                        val torrent = torrentController.torrents.value.firstOrNull { it.infoHash == item.infoHash }
                        val vFile = torrent?.files?.firstOrNull { it.index == item.torrentFileIndex }
                        if (torrent != null && vFile != null) {
                            SidecarSubtitleFinder.findInTorrentFiles(
                                item.infoHash,
                                vFile,
                                torrent.files,
                                settings.preferredSubtitleLanguage
                            )
                        } else emptyList()
                    }
                    item.localPath != null -> {
                        SidecarSubtitleFinder.findForLocalFile(
                            item.localPath,
                            settings.preferredSubtitleLanguage
                        )
                    }
                    else -> emptyList()
                }

                if (sidecars.isNotEmpty()) {
                    mediaItemBuilder.setSubtitleConfigurations(
                        sidecars.mapIndexed { idx, sub ->
                            MediaItem.SubtitleConfiguration.Builder(sub.uriString.toUri())
                                .setMimeType(sub.mimeType)
                                .setLanguage(sub.language)
                                .setLabel(sub.label)
                                .setSelectionFlags(if (idx == 0) C.SELECTION_FLAG_DEFAULT else 0)
                                .build()
                        }
                    )
                }

                val saved = playbackHistoryDao.getByKey(item.mediaKey)
                player.setMediaItem(mediaItemBuilder.build())
                player.prepare()
                if (saved != null && saved.positionMs > 3_000L && saved.positionMs < (saved.durationMs - 5_000L)) {
                    player.seekTo(saved.positionMs)
                }
                player.playWhenReady = true
            }
        }
        return player
    }

    @OptIn(UnstableApi::class)
    private fun buildCompositeDataSourceFactory(item: PlayableMediaItem?): DataSource.Factory {
        val defaultFactory = DefaultDataSource.Factory(application)
        val torrentFactory = TorrentStreamDataSource.Factory(torrentController)

        return DataSource.Factory {
            val active = _activeItem.value ?: item
            when (active?.origin) {
                MediaOrigin.TORRENT_STREAM -> torrentFactory.createDataSource()
                MediaOrigin.PAIRED_COMPUTER -> {
                    val computer = active.desktopId?.let { id ->
                        desktopRepository.pairedComputers.value.firstOrNull { it.id == id }
                    }
                    if (computer != null) {
                        val okClient = remoteClient.pinnedClientFor(computer)
                        val token = remoteClient.bearerTokenFor(computer)
                        OkHttpDataSource.Factory(okClient)
                            .setDefaultRequestProperties(mapOf("Authorization" to "Bearer $token"))
                            .createDataSource()
                    } else {
                        defaultFactory.createDataSource()
                    }
                }
                else -> defaultFactory.createDataSource()
            }
        }
    }

    fun nextEpisode(): PlayableMediaItem? {
        val current = _activeItem.value ?: return null
        val all = playableItems.value
        val idx = all.indexOfFirst { it.mediaKey == current.mediaKey }
        if (idx >= 0 && idx + 1 < all.size) {
            return all[idx + 1]
        }
        return null
    }

    fun selectSubtitleTrack(option: TrackOption?) {
        val player = exoPlayer ?: return
        val paramsBuilder = player.trackSelectionParameters.buildUpon()
        if (option == null) {
            paramsBuilder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
        } else {
            paramsBuilder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
            val group = player.currentTracks.groups.getOrNull(option.groupIndex) ?: return
            paramsBuilder.setOverrideForType(
                TrackSelectionOverride(group.mediaTrackGroup, option.trackIndex)
            )
        }
        player.trackSelectionParameters = paramsBuilder.build()
    }

    fun selectAudioTrack(option: TrackOption) {
        val player = exoPlayer ?: return
        val group = player.currentTracks.groups.getOrNull(option.groupIndex) ?: return
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, option.trackIndex))
            .build()
    }

    fun setPlaybackSpeed(speed: Float) {
        val clamped = speed.coerceIn(0.25f, 3.0f)
        _playbackSpeed.value = clamped
        exoPlayer?.setPlaybackSpeed(clamped)
    }

    fun saveProgress() {
        val player = exoPlayer ?: return
        val item = _activeItem.value ?: return
        val pos = player.currentPosition.coerceAtLeast(0L)
        val dur = player.duration.coerceAtLeast(0L)
        if (dur <= 0L) return
        viewModelScope.launch {
            playbackHistoryDao.upsert(
                PlaybackHistoryEntity(
                    mediaKey = item.mediaKey,
                    title = item.title,
                    positionMs = pos,
                    durationMs = dur,
                    lastPlayedAtMs = System.currentTimeMillis()
                )
            )
        }
    }

    private fun refreshTrackOptions(tracks: Tracks) {
        val subs = mutableListOf<TrackOption>()
        val audios = mutableListOf<TrackOption>()
        tracks.groups.forEachIndexed { gIdx, group ->
            for (tIdx in 0 until group.length) {
                val fmt = group.getTrackFormat(tIdx)
                val lang = fmt.language ?: "und"
                val label = fmt.label ?: lang.uppercase()
                val opt = TrackOption(
                    groupIndex = gIdx,
                    trackIndex = tIdx,
                    label = label,
                    language = lang,
                    selected = group.isTrackSelected(tIdx)
                )
                when (group.type) {
                    C.TRACK_TYPE_TEXT -> subs += opt
                    C.TRACK_TYPE_AUDIO -> audios += opt
                }
            }
        }
        _subtitleTracks.value = subs
        _audioTracks.value = audios
    }

    override fun onCleared() {
        saveProgress()
        exoPlayer?.release()
        exoPlayer = null
        super.onCleared()
    }

    class Factory(
        private val context: Context,
        private val container: AppContainer
    ) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            val settingsState = container.settingsRepository.settingsFlow
                .stateIn(container.appScope, SharingStarted.Eagerly, DdmSettings())
            return PlayerViewModel(
                application = context.applicationContext as Application,
                phoneDownloadManager = container.phoneDownloadManager,
                torrentController = container.torrentController,
                desktopRepository = container.desktopRepository,
                remoteClient = container.remoteClient,
                playbackHistoryDao = container.database.playbackHistoryDao(),
                settingsFlow = settingsState
            ) as T
        }
    }
}
