package com.example.ui.screens.computers

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.LinkOff
import androidx.compose.material.icons.outlined.Pause
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.RemoveCircleOutline
import androidx.compose.material.icons.outlined.Stop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.example.R
import com.example.data.PairedComputerEntity
import com.example.downloads.DownloadPlanner
import com.example.naming.FileTypes
import com.example.remote.ComputerConnectionState
import com.example.remote.ComputerLiveState
import com.example.remote.DesktopDownloadInfo
import com.example.ui.components.AddDownloadDialog
import com.example.ui.components.DdmEmptyState
import com.example.ui.components.MonoMetricText
import com.example.ui.components.SmoothProgressBar
import com.example.ui.components.StatusPill
import com.example.ui.viewmodels.ComputersViewModel
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ComputersScreen(
    viewModel: ComputersViewModel,
    onPairComputer: () -> Unit,
    onPlayRemoteMediaKey: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }

    DisposableEffect(Unit) {
        viewModel.setVisible(true)
        onDispose { viewModel.setVisible(false) }
    }

    val torrentTooLargeMsg = stringResource(R.string.error_torrent_too_large)
    LaunchedEffect(state.actionError) {
        val err = state.actionError ?: return@LaunchedEffect
        val display = if (err == "10MB") torrentTooLargeMsg else err
        snackbarHostState.showSnackbar(display)
        viewModel.clearError()
    }

    var showAddDialog by remember { mutableStateOf(false) }
    var pendingTorrentStartNow by remember { mutableStateOf(true) }
    var pendingDeleteItem by remember { mutableStateOf<Pair<PairedComputerEntity, DesktopDownloadInfo>?>(null) }
    var pendingRenameComputer by remember { mutableStateOf<PairedComputerEntity?>(null) }
    var renameText by remember { mutableStateOf("") }
    var pendingUnpairComputer by remember { mutableStateOf<PairedComputerEntity?>(null) }

    val torrentPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        val selected = state.selectedState?.computer ?: return@rememberLauncherForActivityResult
        if (uri != null) {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            if (bytes != null) {
                if (bytes.size > 10 * 1024 * 1024) {
                    scope.launch { snackbarHostState.showSnackbar(torrentTooLargeMsg) }
                } else {
                    viewModel.uploadTorrent(selected, bytes, pendingTorrentStartNow)
                    showAddDialog = false
                }
            }
        }
    }

    Scaffold(
        modifier = modifier.fillMaxSize(),
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.computers_title)) },
                actions = {
                    if (state.computers.isNotEmpty()) {
                        IconButton(
                            onClick = { viewModel.refreshNow() },
                            modifier = Modifier.testTag("refresh_computers_button")
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.Refresh,
                                contentDescription = stringResource(R.string.action_retry)
                            )
                        }
                    }
                    IconButton(
                        onClick = onPairComputer,
                        modifier = Modifier.testTag("pair_computer_top_button")
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.QrCodeScanner,
                            contentDescription = stringResource(R.string.action_pair_computer)
                        )
                    }
                }
            )
        },
        floatingActionButton = {
            val selected = state.selectedState
            if (selected != null && selected.connectionState == ComputerConnectionState.CONNECTED) {
                FloatingActionButton(
                    onClick = { showAddDialog = true },
                    modifier = Modifier.testTag("fab_add_remote_download")
                ) {
                    Icon(
                        imageVector = Icons.Filled.Add,
                        contentDescription = stringResource(R.string.cd_add_download)
                    )
                }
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
                    .widthIn(max = 840.dp)
            ) {
                if (state.computers.isEmpty()) {
                    DdmEmptyState(
                        icon = Icons.Outlined.Computer,
                        title = stringResource(R.string.empty_computers_title),
                        subtitle = stringResource(R.string.empty_computers_subtitle),
                        actionLabel = stringResource(R.string.action_pair_computer),
                        onAction = onPairComputer,
                        actionTestTag = "pair_computer_empty_button"
                    )
                } else {
                    // Paired computer selector strip
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        items(state.computers, key = { it.computer.id }) { live ->
                            FilterChip(
                                selected = live.computer.id == state.selectedState?.computer?.id,
                                onClick = { viewModel.selectComputer(live.computer.id) },
                                label = { Text(live.computer.name) },
                                leadingIcon = {
                                    Icon(
                                        imageVector = Icons.Outlined.Computer,
                                        contentDescription = stringResource(R.string.cd_computer_icon),
                                        modifier = Modifier.size(18.dp)
                                    )
                                },
                                modifier = Modifier.testTag("computer_chip_${live.computer.id}")
                            )
                        }
                    }

                    state.selectedState?.let { live ->
                        ComputerDetailPane(
                            live = live,
                            onPairAgain = onPairComputer,
                            onRename = {
                                renameText = live.computer.name
                                pendingRenameComputer = live.computer
                            },
                            onUnpair = { pendingUnpairComputer = live.computer },
                            onControlQueue = { queueName, start ->
                                viewModel.controlQueue(live.computer, queueName, start)
                            },
                            onPauseItem = { id -> viewModel.act(live.computer, "pause", listOf(id)) },
                            onStartItem = { id -> viewModel.act(live.computer, "start", listOf(id)) },
                            onRemoveItem = { id -> viewModel.act(live.computer, "remove", listOf(id)) },
                            onDeleteItemRequest = { dl -> pendingDeleteItem = live.computer to dl },
                            onPlayItem = { dl ->
                                onPlayRemoteMediaKey("desktop:${live.computer.id}:${dl.id}")
                            }
                        )
                    }
                }
            }
        }
    }

    if (showAddDialog) {
        val selected = state.selectedState?.computer
        AddDownloadDialog(
            pairedComputers = state.computers.map { it.computer },
            initialTargetComputerId = selected?.id,
            onDismiss = { showAddDialog = false },
            onSubmitUrl = { url, targetId, startNow ->
                val target = state.computers.firstOrNull { it.computer.id == targetId }?.computer ?: selected
                if (target != null) {
                    viewModel.addUrl(target, url, startNow)
                }
                showAddDialog = false
            },
            onPickTorrentFile = { _, startNow ->
                pendingTorrentStartNow = startNow
                torrentPicker.launch(arrayOf("application/x-bittorrent", "*/*"))
            }
        )
    }

    pendingDeleteItem?.let { (computer, dl) ->
        AlertDialog(
            onDismissRequest = { pendingDeleteItem = null },
            title = { Text(stringResource(R.string.confirm_delete_title)) },
            text = { Text(stringResource(R.string.confirm_delete_message, dl.file)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.act(computer, "delete", listOf(dl.id))
                        pendingDeleteItem = null
                    },
                    modifier = Modifier.testTag("confirm_remote_delete")
                ) {
                    Text(stringResource(R.string.action_delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDeleteItem = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }

    pendingRenameComputer?.let { comp ->
        AlertDialog(
            onDismissRequest = { pendingRenameComputer = null },
            title = { Text(stringResource(R.string.rename_computer_title)) },
            text = {
                OutlinedTextField(
                    value = renameText,
                    onValueChange = { renameText = it },
                    label = { Text(stringResource(R.string.rename_computer_label)) },
                    singleLine = true,
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("rename_computer_input")
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        viewModel.renameComputer(comp.id, renameText)
                        pendingRenameComputer = null
                    }
                ) {
                    Text(stringResource(R.string.action_confirm))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingRenameComputer = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }

    pendingUnpairComputer?.let { comp ->
        AlertDialog(
            onDismissRequest = { pendingUnpairComputer = null },
            title = { Text(stringResource(R.string.confirm_unpair_title, comp.name)) },
            text = { Text(stringResource(R.string.confirm_unpair_message, comp.name)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        viewModel.unpairComputer(comp)
                        pendingUnpairComputer = null
                    }
                ) {
                    Text(stringResource(R.string.action_unpair))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingUnpairComputer = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }
}

@Composable
private fun ComputerDetailPane(
    live: ComputerLiveState,
    onPairAgain: () -> Unit,
    onRename: () -> Unit,
    onUnpair: () -> Unit,
    onControlQueue: (String, Boolean) -> Unit,
    onPauseItem: (String) -> Unit,
    onStartItem: (String) -> Unit,
    onRemoveItem: (String) -> Unit,
    onDeleteItemRequest: (DesktopDownloadInfo) -> Unit,
    onPlayItem: (DesktopDownloadInfo) -> Unit
) {
    val listAnswer = live.listAnswer

    LazyColumn(
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 96.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        // Connection status & metrics card
        item {
            ComputerStatusHeaderCard(
                live = live,
                onPairAgain = onPairAgain,
                onRename = onRename,
                onUnpair = onUnpair
            )
        }

        // Queues strip
        if (listAnswer != null && listAnswer.queues.isNotEmpty()) {
            item {
                Text(
                    text = stringResource(R.string.section_queues),
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
            item {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(listAnswer.queues, key = { it.name }) { queue ->
                        Surface(
                            shape = MaterialTheme.shapes.medium,
                            color = MaterialTheme.colorScheme.surfaceContainerHigh
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Text(
                                    text = queue.name,
                                    style = MaterialTheme.typography.labelLarge
                                )
                                OutlinedButton(
                                    onClick = { onControlQueue(queue.name, !queue.running) },
                                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                                    modifier = Modifier.testTag("queue_toggle_${queue.name}")
                                ) {
                                    Icon(
                                        imageVector = if (queue.running) Icons.Outlined.Stop else Icons.Outlined.PlayArrow,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp)
                                    )
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Text(
                                        text = if (queue.running) {
                                            stringResource(R.string.action_stop)
                                        } else {
                                            stringResource(R.string.action_start)
                                        }
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        // Sent files awaiting/downloading on phone
        if (listAnswer != null && listAnswer.sent.isNotEmpty()) {
            item {
                Text(
                    text = stringResource(R.string.section_sent_files),
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.primary
                )
            }
            items(listAnswer.sent, key = { "sent_${it.id}" }) { sent ->
                Card(
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.padding(14.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = sent.name,
                                style = MaterialTheme.typography.titleSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            MonoMetricText(text = DownloadPlanner.formatBytes(sent.size))
                        }
                        StatusPill(
                            label = stringResource(R.string.status_downloading),
                            containerColor = MaterialTheme.colorScheme.primary,
                            contentColor = MaterialTheme.colorScheme.onPrimary
                        )
                    }
                }
            }
        }

        // Desktop downloads list
        if (listAnswer != null) {
            item {
                Text(
                    text = stringResource(R.string.section_computer_downloads),
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
            if (listAnswer.downloads.isEmpty()) {
                item {
                    Text(
                        text = stringResource(R.string.empty_computer_downloads, live.computer.name),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(vertical = 12.dp)
                    )
                }
            } else {
                items(listAnswer.downloads, key = { it.id }) { dl ->
                    DesktopDownloadCard(
                        item = dl,
                        onPause = { onPauseItem(dl.id) },
                        onStart = { onStartItem(dl.id) },
                        onRemove = { onRemoveItem(dl.id) },
                        onDeleteRequest = { onDeleteItemRequest(dl) },
                        onPlay = { onPlayItem(dl) }
                    )
                }
            }
        }
    }
}

@Composable
private fun ComputerStatusHeaderCard(
    live: ComputerLiveState,
    onPairAgain: () -> Unit,
    onRename: () -> Unit,
    onUnpair: () -> Unit
) {
    val stateLabel = when (live.connectionState) {
        ComputerConnectionState.CONNECTED -> stringResource(R.string.computer_state_connected)
        ComputerConnectionState.LOOKING -> stringResource(R.string.computer_state_looking)
        ComputerConnectionState.UNREACHABLE_NO_WIFI -> stringResource(R.string.computer_state_no_wifi)
        ComputerConnectionState.UNREACHABLE_CLOSED_OR_OFF -> stringResource(R.string.computer_state_unreachable)
        ComputerConnectionState.FORGOTTEN_NOT_PAIRED -> stringResource(R.string.computer_state_forgotten)
        ComputerConnectionState.BUSY_NO_ANSWER -> stringResource(R.string.computer_state_busy)
    }

    val isConnected = live.connectionState == ComputerConnectionState.CONNECTED
    val isError = live.connectionState == ComputerConnectionState.FORGOTTEN_NOT_PAIRED

    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier
            .fillMaxWidth()
            .testTag("computer_status_card")
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = live.computer.name,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold
                    )
                    MonoMetricText(text = "${live.computer.host}:${live.computer.port}")
                }
                Row {
                    IconButton(onClick = onRename) {
                        Icon(Icons.Outlined.Edit, contentDescription = stringResource(R.string.action_rename))
                    }
                    IconButton(onClick = onUnpair) {
                        Icon(Icons.Outlined.LinkOff, contentDescription = stringResource(R.string.action_unpair))
                    }
                }
            }

            StatusPill(
                label = stateLabel,
                containerColor = when {
                    isConnected -> MaterialTheme.colorScheme.tertiaryContainer
                    isError -> MaterialTheme.colorScheme.errorContainer
                    else -> MaterialTheme.colorScheme.surfaceVariant
                },
                contentColor = when {
                    isConnected -> MaterialTheme.colorScheme.onTertiaryContainer
                    isError -> MaterialTheme.colorScheme.onErrorContainer
                    else -> MaterialTheme.colorScheme.onSurfaceVariant
                }
            )

            live.listAnswer?.let { answer ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    MonoMetricText(
                        text = stringResource(
                            R.string.computer_total_speed,
                            DownloadPlanner.formatSpeed(answer.speed)
                        ),
                        color = MaterialTheme.colorScheme.primary
                    )
                    MonoMetricText(
                        text = stringResource(
                            R.string.computer_free_space,
                            DownloadPlanner.formatBytes(answer.free)
                        )
                    )
                }
            }

            if (live.connectionState == ComputerConnectionState.FORGOTTEN_NOT_PAIRED) {
                Button(
                    onClick = onPairAgain,
                    modifier = Modifier.testTag("re_pair_button")
                ) {
                    Text(stringResource(R.string.action_pair_computer))
                }
            }
        }
    }
}

@Composable
private fun DesktopDownloadCard(
    item: DesktopDownloadInfo,
    onPause: () -> Unit,
    onStart: () -> Unit,
    onRemove: () -> Unit,
    onDeleteRequest: () -> Unit,
    onPlay: () -> Unit
) {
    val isCompleted = item.status.equals("completed", ignoreCase = true)
    val isDownloading = item.status.equals("downloading", ignoreCase = true)
    val progress = if (item.size > 0L) {
        (item.downloaded.toFloat() / item.size.toFloat()).coerceIn(0f, 1f)
    } else if (isCompleted) 1f else null

    val eta = if (isDownloading) {
        DownloadPlanner.computeEtaSeconds(item.size, item.downloaded, item.speed)
    } else null

    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier
            .fillMaxWidth()
            .testTag("desktop_download_card_${item.id}")
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = item.file,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                Spacer(modifier = Modifier.width(8.dp))
                StatusPill(
                    label = item.status,
                    containerColor = if (isCompleted) {
                        MaterialTheme.colorScheme.tertiaryContainer
                    } else {
                        MaterialTheme.colorScheme.primaryContainer
                    },
                    contentColor = if (isCompleted) {
                        MaterialTheme.colorScheme.onTertiaryContainer
                    } else {
                        MaterialTheme.colorScheme.onPrimaryContainer
                    }
                )
            }

            if (!isCompleted) {
                SmoothProgressBar(progress = progress)
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                val sizeStr = if (item.size > 0L) {
                    stringResource(
                        R.string.progress_bytes_of,
                        DownloadPlanner.formatBytes(item.downloaded),
                        DownloadPlanner.formatBytes(item.size)
                    )
                } else {
                    DownloadPlanner.formatBytes(item.downloaded)
                }
                MonoMetricText(text = sizeStr)

                if (isDownloading) {
                    val speedStr = buildString {
                        append(DownloadPlanner.formatSpeed(item.speed))
                        if (eta != null) {
                            append(" • ")
                            append(DownloadPlanner.formatDuration(eta))
                        }
                    }
                    MonoMetricText(text = speedStr, color = MaterialTheme.colorScheme.primary)
                }
            }

            if (!item.error.isNullOrBlank()) {
                Text(
                    text = item.error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.End
            ) {
                if (isCompleted && FileTypes.isPlayableMedia(item.file)) {
                    TextButton(onClick = onPlay) {
                        Icon(Icons.Filled.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(4.dp))
                        Text(stringResource(R.string.action_play))
                    }
                }
                if (isDownloading) {
                    IconButton(
                        onClick = onPause,
                        modifier = Modifier.testTag("remote_pause_${item.id}")
                    ) {
                        Icon(Icons.Outlined.Pause, contentDescription = stringResource(R.string.action_pause))
                    }
                } else if (!isCompleted) {
                    IconButton(
                        onClick = onStart,
                        modifier = Modifier.testTag("remote_start_${item.id}")
                    ) {
                        Icon(Icons.Outlined.PlayArrow, contentDescription = stringResource(R.string.action_start))
                    }
                }
                IconButton(onClick = onRemove) {
                    Icon(
                        Icons.Outlined.RemoveCircleOutline,
                        contentDescription = stringResource(R.string.action_remove)
                    )
                }
                IconButton(
                    onClick = onDeleteRequest,
                    modifier = Modifier.testTag("remote_delete_${item.id}")
                ) {
                    Icon(Icons.Outlined.DeleteOutline, contentDescription = stringResource(R.string.action_delete))
                }
            }
        }
    }
}
