package com.example.ui.screens.player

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
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.AudioFile
import androidx.compose.material.icons.outlined.Movie
import androidx.compose.material.icons.outlined.VideoLibrary
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.example.R
import com.example.downloads.DownloadPlanner
import com.example.player.MediaOrigin
import com.example.player.PlayableMediaItem
import com.example.ui.components.DdmEmptyState
import com.example.ui.components.MonoMetricText
import com.example.ui.components.StatusPill
import com.example.ui.viewmodels.PlayerViewModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlayerHubScreen(
    viewModel: PlayerViewModel,
    onPlayMedia: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val items by viewModel.playableItems.collectAsStateWithLifecycle()
    val localItems = items.filter { it.origin != MediaOrigin.PAIRED_COMPUTER }
    val remoteItems = items.filter { it.origin == MediaOrigin.PAIRED_COMPUTER }

    Scaffold(
        modifier = modifier.fillMaxSize(),
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.player_hub_title)) }
            )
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
                if (items.isEmpty()) {
                    DdmEmptyState(
                        icon = Icons.Outlined.VideoLibrary,
                        title = stringResource(R.string.empty_player_title),
                        subtitle = stringResource(R.string.empty_player_subtitle)
                    )
                } else {
                    LazyColumn(
                        contentPadding = PaddingValues(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        if (localItems.isNotEmpty()) {
                            item {
                                Text(
                                    text = stringResource(R.string.player_section_phone),
                                    style = MaterialTheme.typography.titleSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                            items(localItems, key = { it.mediaKey }) { media ->
                                PlayableMediaCard(
                                    item = media,
                                    onClick = { onPlayMedia(media.mediaKey) }
                                )
                            }
                        }

                        if (remoteItems.isNotEmpty()) {
                            item {
                                Text(
                                    text = stringResource(R.string.player_section_computer),
                                    style = MaterialTheme.typography.titleSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(top = 8.dp)
                                )
                            }
                            items(remoteItems, key = { it.mediaKey }) { media ->
                                PlayableMediaCard(
                                    item = media,
                                    onClick = { onPlayMedia(media.mediaKey) }
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PlayableMediaCard(
    item: PlayableMediaItem,
    onClick: () -> Unit
) {
    Card(
        onClick = onClick,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier
            .fillMaxWidth()
            .testTag("player_item_${item.mediaKey}")
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(
                imageVector = if (item.isVideo) Icons.Outlined.Movie else Icons.Outlined.AudioFile,
                contentDescription = stringResource(R.string.cd_media_icon),
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(32.dp)
            )
            Spacer(modifier = Modifier.width(12.dp))
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Text(
                    text = item.title,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (item.sizeBytes > 0L) {
                        MonoMetricText(text = DownloadPlanner.formatBytes(item.sizeBytes))
                    }
                    if (item.origin == MediaOrigin.TORRENT_STREAM) {
                        StatusPill(
                            label = stringResource(R.string.player_streaming_torrent),
                            containerColor = MaterialTheme.colorScheme.tertiaryContainer,
                            contentColor = MaterialTheme.colorScheme.onTertiaryContainer
                        )
                    }
                    if (item.resumePositionMs > 3_000L) {
                        StatusPill(
                            label = stringResource(
                                R.string.player_resume_from,
                                DownloadPlanner.formatDuration(item.resumePositionMs / 1000L)
                            ),
                            containerColor = MaterialTheme.colorScheme.primaryContainer,
                            contentColor = MaterialTheme.colorScheme.onPrimaryContainer
                        )
                    }
                }
            }
            IconButton(onClick = onClick) {
                Icon(
                    imageVector = Icons.Filled.PlayArrow,
                    contentDescription = stringResource(R.string.action_play)
                )
            }
        }
    }
}
