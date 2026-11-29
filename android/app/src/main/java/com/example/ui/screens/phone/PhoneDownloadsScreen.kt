package com.example.ui.screens.phone

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.net.toUri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.BatterySaver
import androidx.compose.material.icons.outlined.CloudDownload
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.FolderOpen
import androidx.compose.material.icons.outlined.InstallMobile
import androidx.compose.material.icons.outlined.Pause
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.WifiOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.example.R
import com.example.data.PhoneDownloadEntity
import com.example.data.PhoneDownloadStatus
import com.example.downloads.DownloadPlanner
import com.example.naming.FileTypes
import com.example.torrent.TorrentItem
import com.example.torrent.TorrentUiStatus
import com.example.ui.components.AddDownloadDialog
import com.example.ui.components.DdmEmptyState
import com.example.ui.components.MonoMetricText
import com.example.ui.components.SmoothProgressBar
import com.example.ui.components.StatusPill
import com.example.ui.viewmodels.PhoneDownloadFilter
import com.example.ui.viewmodels.PhoneDownloadsViewModel
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PhoneDownloadsScreen(
    viewModel: PhoneDownloadsViewModel,
    onPlayMediaKey: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }

    var showAddDialog by remember { mutableStateOf(false) }
    var pendingTorrentTargetComputer by remember { mutableStateOf<String?>(null) }
    var pendingTorrentStartNow by remember { mutableStateOf(true) }
    var pendingDeleteDownload by remember { mutableStateOf<PhoneDownloadEntity?>(null) }

    val torrentTooLargeMsg = stringResource(R.string.error_torrent_too_large)
    val torrentPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri != null) {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            if (bytes != null) {
                if (bytes.size > 10 * 1024 * 1024) {
                    scope.launch { snackbarHostState.showSnackbar(torrentTooLargeMsg) }
                } else {
                    val name = uri.lastPathSegment?.substringAfterLast('/') ?: "Torrent"
                    viewModel.addTorrentBytes(
                        bytes = bytes,
                        fileName = name,
                        targetComputerId = pendingTorrentTargetComputer,
                        startNow = pendingTorrentStartNow
                    )
                    showAddDialog = false
                }
            }
        }
    }

    val powerManager = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
    val isPowerSave = powerManager?.isPowerSaveMode == true

    Scaffold(
        modifier = modifier.fillMaxSize(),
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(
                            text = stringResource(R.string.phone_downloads_title),
                            style = MaterialTheme.typography.titleLarge
                        )
                        if (state.activeCount > 0 || state.totalSpeedBytesPerSec > 0L) {
                            Text(
                                text = stringResource(
                                    R.string.phone_speed_summary,
                                    DownloadPlanner.formatSpeed(state.totalSpeedBytesPerSec),
                                    pluralStringResource(
                                        R.plurals.active_download_count,
                                        state.activeCount,
                                        state.activeCount
                                    )
                                ),
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.primary
                            )
                        }
                    }
                }
            )
        },
        floatingActionButton = {
            FloatingActionButton(
                onClick = { showAddDialog = true },
                modifier = Modifier.testTag("fab_add_download")
            ) {
                Icon(
                    imageVector = Icons.Filled.Add,
                    contentDescription = stringResource(R.string.cd_add_download)
                )
            }
        }
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .widthIn(max = 760.dp)
            ) {
                // Filter chips
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    items(PhoneDownloadFilter.entries) { filter ->
                        val label = when (filter) {
                            PhoneDownloadFilter.ALL -> stringResource(R.string.filter_all)
                            PhoneDownloadFilter.ACTIVE -> stringResource(R.string.filter_active)
                            PhoneDownloadFilter.TORRENTS -> stringResource(R.string.filter_torrents)
                            PhoneDownloadFilter.COMPLETED -> stringResource(R.string.filter_completed)
                        }
                        FilterChip(
                            selected = state.filter == filter,
                            onClick = { viewModel.setFilter(filter) },
                            label = { Text(label) },
                            modifier = Modifier.testTag("filter_chip_${filter.name.lowercase()}")
                        )
                    }
                }

                if (state.waitingWifiCount > 0) {
                    InfoBanner(
                        icon = Icons.Outlined.WifiOff,
                        text = stringResource(R.string.banner_waiting_wifi)
                    )
                }
                if (isPowerSave) {
                    InfoBanner(
                        icon = Icons.Outlined.BatterySaver,
                        text = stringResource(R.string.banner_battery_saver)
                    )
                }

                if (state.downloads.isEmpty() && state.torrents.isEmpty()) {
                    DdmEmptyState(
                        icon = Icons.Outlined.CloudDownload,
                        title = stringResource(R.string.empty_phone_title),
                        subtitle = stringResource(R.string.empty_phone_subtitle),
                        actionLabel = stringResource(R.string.add_download_title),
                        onAction = { showAddDialog = true },
                        actionTestTag = "empty_add_download_button"
                    )
                } else {
                    LazyColumn(
                        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 96.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        items(state.torrents, key = { "t_${it.infoHash}" }) { torrent ->
                            TorrentCard(
                                torrent = torrent,
                                onPause = { viewModel.pauseTorrent(torrent.infoHash) },
                                onResume = { viewModel.resumeTorrent(torrent.infoHash) },
                                onOpenFiles = { viewModel.openTorrentFilesDialog(torrent.infoHash) },
                                onStreamVideo = { fileIdx ->
                                    onPlayMediaKey("torrent:${torrent.infoHash}:$fileIdx")
                                },
                                onDelete = { viewModel.removeTorrent(torrent.infoHash, deleteFiles = true) }
                            )
                        }
                        items(state.downloads, key = { "d_${it.id}" }) { item ->
                            PhoneDownloadCard(
                                item = item,
                                onPause = { viewModel.pauseDownload(item.id) },
                                onResume = { viewModel.resumeDownload(item.id) },
                                onPlay = { onPlayMediaKey("phone:${item.id}") },
                                onInstallApk = {
                                    if (item.destinationUri.isNotBlank()) {
                                        val intent = Intent(Intent.ACTION_VIEW).apply {
                                            setDataAndType(
                                                item.destinationUri.toUri(),
                                                "application/vnd.android.package-archive"
                                            )
                                            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        }
                                        runCatching { context.startActivity(intent) }
                                    }
                                },
                                onShareFile = {
                                    if (item.destinationUri.isNotBlank()) {
                                        val shareIntent = Intent(Intent.ACTION_SEND).apply {
                                            type = item.mimeType.ifBlank { "*/*" }
                                            putExtra(Intent.EXTRA_STREAM, item.destinationUri.toUri())
                                            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        }
                                        runCatching {
                                            context.startActivity(Intent.createChooser(shareIntent, item.title))
                                        }
                                    }
                                },
                                onDeleteRequest = { pendingDeleteDownload = item }
                            )
                        }
                    }
                }
            }
        }
    }

    if (showAddDialog) {
        AddDownloadDialog(
            pairedComputers = state.pairedComputers,
            onDismiss = { showAddDialog = false },
            onSubmitUrl = { url, targetId, startNow ->
                viewModel.addLink(url, targetId, startNow)
                showAddDialog = false
            },
            onPickTorrentFile = { targetId, startNow ->
                pendingTorrentTargetComputer = targetId
                pendingTorrentStartNow = startNow
                torrentPicker.launch(arrayOf("application/x-bittorrent", "*/*"))
            }
        )
    }

    pendingDeleteDownload?.let { dl ->
        AlertDialog(
            onDismissRequest = { pendingDeleteDownload = null },
            title = { Text(stringResource(R.string.confirm_delete_title)) },
            text = { Text(stringResource(R.string.confirm_delete_message, dl.fileName)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.deleteDownload(dl.id, deleteFile = true)
                        pendingDeleteDownload = null
                    },
                    modifier = Modifier.testTag("confirm_delete_button")
                ) {
                    Text(stringResource(R.string.action_delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDeleteDownload = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }

    state.selectedTorrentForFiles?.let { torrent ->
        AlertDialog(
            onDismissRequest = { viewModel.openTorrentFilesDialog(null) },
            title = { Text(stringResource(R.string.torrent_files_title)) },
            text = {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(torrent.files, key = { it.index }) { file ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Checkbox(
                                checked = file.selected,
                                onCheckedChange = { checked ->
                                    viewModel.setTorrentFileSelected(torrent.infoHash, file.index, checked)
                                }
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = file.name,
                                    style = MaterialTheme.typography.bodyMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                                MonoMetricText(text = DownloadPlanner.formatBytes(file.sizeBytes))
                            }
                            if (file.isVideo) {
                                IconButton(
                                    onClick = {
                                        viewModel.openTorrentFilesDialog(null)
                                        onPlayMediaKey("torrent:${torrent.infoHash}:${file.index}")
                                    }
                                ) {
                                    Icon(
                                        imageVector = Icons.Filled.PlayArrow,
                                        contentDescription = stringResource(R.string.action_stream_torrent)
                                    )
                                }
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { viewModel.openTorrentFilesDialog(null) }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }
}

@Composable
private fun InfoBanner(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    text: String
) {
    Surface(
        color = MaterialTheme.colorScheme.secondaryContainer,
        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        shape = MaterialTheme.shapes.small,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(18.dp))
            Text(text = text, style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun PhoneDownloadCard(
    item: PhoneDownloadEntity,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onPlay: () -> Unit,
    onInstallApk: () -> Unit,
    onShareFile: () -> Unit,
    onDeleteRequest: () -> Unit
) {
    val status = item.statusEnum
    val statusLabel = when (status) {
        PhoneDownloadStatus.QUEUED -> stringResource(R.string.status_queued)
        PhoneDownloadStatus.CONNECTING -> stringResource(R.string.status_connecting)
        PhoneDownloadStatus.DOWNLOADING -> stringResource(R.string.status_downloading)
        PhoneDownloadStatus.PAUSED -> stringResource(R.string.status_paused)
        PhoneDownloadStatus.COMPLETED -> stringResource(R.string.status_completed)
        PhoneDownloadStatus.FAILED -> stringResource(R.string.status_failed)
        PhoneDownloadStatus.WAITING_WIFI -> stringResource(R.string.status_waiting_wifi)
    }

    val progress = if (item.totalBytes > 0L) {
        (item.downloadedBytes.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (status == PhoneDownloadStatus.COMPLETED) 1f else null

    val etaSeconds = if (status == PhoneDownloadStatus.DOWNLOADING) {
        DownloadPlanner.computeEtaSeconds(item.totalBytes, item.downloadedBytes, item.speedBytesPerSec)
    } else null

    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier
            .fillMaxWidth()
            .testTag("phone_download_card_${item.id}")
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = item.title.ifBlank { item.fileName },
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                Spacer(modifier = Modifier.width(8.dp))
                StatusPill(
                    label = statusLabel,
                    containerColor = when (status) {
                        PhoneDownloadStatus.COMPLETED -> MaterialTheme.colorScheme.tertiaryContainer
                        PhoneDownloadStatus.FAILED -> MaterialTheme.colorScheme.errorContainer
                        PhoneDownloadStatus.DOWNLOADING -> MaterialTheme.colorScheme.primaryContainer
                        else -> MaterialTheme.colorScheme.surfaceVariant
                    },
                    contentColor = when (status) {
                        PhoneDownloadStatus.COMPLETED -> MaterialTheme.colorScheme.onTertiaryContainer
                        PhoneDownloadStatus.FAILED -> MaterialTheme.colorScheme.onErrorContainer
                        PhoneDownloadStatus.DOWNLOADING -> MaterialTheme.colorScheme.onPrimaryContainer
                        else -> MaterialTheme.colorScheme.onSurfaceVariant
                    }
                )
            }

            if (status != PhoneDownloadStatus.COMPLETED) {
                SmoothProgressBar(progress = progress)
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val sizeLabel = if (item.totalBytes > 0L) {
                    stringResource(
                        R.string.progress_bytes_of,
                        DownloadPlanner.formatBytes(item.downloadedBytes),
                        DownloadPlanner.formatBytes(item.totalBytes)
                    )
                } else {
                    DownloadPlanner.formatBytes(item.downloadedBytes)
                }
                MonoMetricText(text = sizeLabel)

                if (status == PhoneDownloadStatus.DOWNLOADING) {
                    val speedText = buildString {
                        append(DownloadPlanner.formatSpeed(item.speedBytesPerSec))
                        if (etaSeconds != null) {
                            append(" • ")
                            append(DownloadPlanner.formatDuration(etaSeconds))
                        }
                    }
                    MonoMetricText(text = speedText, color = MaterialTheme.colorScheme.primary)
                } else if (item.connections > 1 && status != PhoneDownloadStatus.COMPLETED) {
                    MonoMetricText(
                        text = pluralStringResource(
                            R.plurals.connection_count,
                            item.connections,
                            item.connections
                        )
                    )
                }
            }

            if (!item.errorMessage.isNullOrBlank() && status == PhoneDownloadStatus.FAILED) {
                Text(
                    text = item.errorMessage,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
                verticalAlignment = Alignment.CenterVertically
            ) {
                when (status) {
                    PhoneDownloadStatus.DOWNLOADING,
                    PhoneDownloadStatus.CONNECTING,
                    PhoneDownloadStatus.QUEUED,
                    PhoneDownloadStatus.WAITING_WIFI -> {
                        IconButton(
                            onClick = onPause,
                            modifier = Modifier.testTag("pause_download_${item.id}")
                        ) {
                            Icon(Icons.Outlined.Pause, contentDescription = stringResource(R.string.action_pause))
                        }
                    }
                    PhoneDownloadStatus.PAUSED,
                    PhoneDownloadStatus.FAILED -> {
                        IconButton(
                            onClick = onResume,
                            modifier = Modifier.testTag("resume_download_${item.id}")
                        ) {
                            Icon(Icons.Outlined.PlayArrow, contentDescription = stringResource(R.string.action_resume))
                        }
                    }
                    PhoneDownloadStatus.COMPLETED -> {
                        if (FileTypes.isPlayableMedia(item.fileName)) {
                            TextButton(
                                onClick = onPlay,
                                modifier = Modifier.testTag("play_download_${item.id}")
                            ) {
                                Icon(Icons.Filled.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(modifier = Modifier.width(4.dp))
                                Text(stringResource(R.string.action_play))
                            }
                        }
                        if (FileTypes.isApkFile(item.fileName)) {
                            TextButton(
                                onClick = onInstallApk,
                                modifier = Modifier.testTag("install_apk_${item.id}")
                            ) {
                                Icon(Icons.Outlined.InstallMobile, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(modifier = Modifier.width(4.dp))
                                Text(stringResource(R.string.action_install))
                            }
                        }
                        IconButton(onClick = onShareFile) {
                            Icon(Icons.Outlined.Share, contentDescription = stringResource(R.string.action_share))
                        }
                    }
                }
                IconButton(
                    onClick = onDeleteRequest,
                    modifier = Modifier.testTag("delete_download_${item.id}")
                ) {
                    Icon(Icons.Outlined.DeleteOutline, contentDescription = stringResource(R.string.action_delete))
                }
            }
        }
    }
}

@Composable
private fun TorrentCard(
    torrent: TorrentItem,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onOpenFiles: () -> Unit,
    onStreamVideo: (fileIndex: Int) -> Unit,
    onDelete: () -> Unit
) {
    val statusLabel = when (torrent.status) {
        TorrentUiStatus.CHECKING -> stringResource(R.string.status_checking)
        TorrentUiStatus.DOWNLOADING_METADATA -> stringResource(R.string.status_metadata)
        TorrentUiStatus.DOWNLOADING -> stringResource(R.string.status_downloading)
        TorrentUiStatus.SEEDING -> stringResource(R.string.status_seeding)
        TorrentUiStatus.PAUSED -> stringResource(R.string.status_paused)
        TorrentUiStatus.COMPLETED -> stringResource(R.string.status_completed)
        TorrentUiStatus.ERROR -> stringResource(R.string.status_failed)
    }
    val progress = if (torrent.totalBytes > 0L) {
        (torrent.downloadedBytes.toFloat() / torrent.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else null

    val firstVideo = torrent.files.firstOrNull { it.isVideo && it.selected }

    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier
            .fillMaxWidth()
            .testTag("torrent_card_${torrent.infoHash}")
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = torrent.name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                Spacer(modifier = Modifier.width(8.dp))
                StatusPill(
                    label = statusLabel,
                    containerColor = MaterialTheme.colorScheme.primaryContainer,
                    contentColor = MaterialTheme.colorScheme.onPrimaryContainer
                )
            }

            if (torrent.isStreaming) {
                StatusPill(
                    label = stringResource(R.string.torrent_streaming_badge),
                    containerColor = MaterialTheme.colorScheme.tertiaryContainer,
                    contentColor = MaterialTheme.colorScheme.onTertiaryContainer
                )
            }

            SmoothProgressBar(progress = progress)

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                val seedsLabel = pluralStringResource(R.plurals.torrent_seeds_count, torrent.seeds, torrent.seeds)
                val peersLabel = pluralStringResource(R.plurals.torrent_peers_count, torrent.peers, torrent.peers)
                MonoMetricText(
                    text = stringResource(
                        R.string.torrent_peers_format,
                        seedsLabel,
                        peersLabel
                    )
                )
                MonoMetricText(
                    text = DownloadPlanner.formatSpeed(torrent.downloadRate),
                    color = MaterialTheme.colorScheme.primary
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End,
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (firstVideo != null) {
                    TextButton(
                        onClick = { onStreamVideo(firstVideo.index) },
                        modifier = Modifier.testTag("stream_torrent_${torrent.infoHash}")
                    ) {
                        Icon(Icons.Filled.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(4.dp))
                        Text(stringResource(R.string.action_stream_torrent))
                    }
                }
                if (torrent.files.isNotEmpty()) {
                    TextButton(
                        onClick = onOpenFiles,
                        modifier = Modifier.testTag("files_torrent_${torrent.infoHash}")
                    ) {
                        Icon(Icons.Outlined.FolderOpen, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(4.dp))
                        Text(stringResource(R.string.action_torrent_files))
                    }
                }
                if (torrent.status == TorrentUiStatus.PAUSED) {
                    IconButton(onClick = onResume) {
                        Icon(Icons.Outlined.PlayArrow, contentDescription = stringResource(R.string.action_resume))
                    }
                } else {
                    IconButton(onClick = onPause) {
                        Icon(Icons.Outlined.Pause, contentDescription = stringResource(R.string.action_pause))
                    }
                }
                IconButton(onClick = onDelete) {
                    Icon(Icons.Outlined.DeleteOutline, contentDescription = stringResource(R.string.action_delete))
                }
            }
        }
    }
}
