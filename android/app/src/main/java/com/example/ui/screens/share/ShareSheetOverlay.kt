package com.example.ui.screens.share

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.example.R
import com.example.remote.VideoQualityOption
import com.example.ui.viewmodels.IncomingSharePayload
import com.example.ui.viewmodels.ShareSheetState
import com.example.ui.viewmodels.ShareSheetViewModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareSheetOverlay(
    payload: IncomingSharePayload,
    viewModel: ShareSheetViewModel,
    onDismiss: () -> Unit
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val computers by viewModel.pairedComputers.collectAsStateWithLifecycle()
    var rememberChoice by remember { mutableStateOf(false) }

    LaunchedEffect(payload) {
        viewModel.setPayload(payload)
    }

    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text(
                text = stringResource(R.string.share_sheet_title),
                style = MaterialTheme.typography.titleLarge
            )
            Text(
                text = payload.displayLabel,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )

            when (val s = state) {
                ShareSheetState.PickingTarget -> {
                    Button(
                        onClick = { viewModel.sendToPhone(payload, rememberChoice) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(48.dp)
                            .testTag("share_to_phone_button")
                    ) {
                        Icon(Icons.Outlined.PhoneAndroid, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(stringResource(R.string.target_this_phone))
                    }

                    computers.forEach { comp ->
                        OutlinedButton(
                            onClick = { viewModel.sendToComputer(payload, comp, null, rememberChoice) },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(48.dp)
                                .testTag("share_to_computer_${comp.id}")
                        ) {
                            Icon(Icons.Outlined.Computer, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(modifier = Modifier.width(8.dp))
                            Text(comp.name)
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Checkbox(
                            checked = rememberChoice,
                            onCheckedChange = { rememberChoice = it }
                        )
                        Text(
                            text = stringResource(R.string.share_remember_choice),
                            style = MaterialTheme.typography.bodyMedium
                        )
                    }
                }

                ShareSheetState.Sending -> {
                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                    Text(
                        text = stringResource(R.string.pair_connecting),
                        style = MaterialTheme.typography.bodyMedium
                    )
                }

                is ShareSheetState.NeedsVideoQuality -> {
                    Text(
                        text = stringResource(R.string.share_quality_title),
                        style = MaterialTheme.typography.titleMedium
                    )
                    VideoQualityOption.entries.forEach { option ->
                        val label = when (option) {
                            VideoQualityOption.BEST -> stringResource(R.string.quality_best)
                            VideoQualityOption.Q1080 -> stringResource(R.string.quality_1080)
                            VideoQualityOption.Q720 -> stringResource(R.string.quality_720)
                            VideoQualityOption.Q480 -> stringResource(R.string.quality_480)
                            VideoQualityOption.AUDIO -> stringResource(R.string.quality_audio)
                            VideoQualityOption.MP3 -> stringResource(R.string.quality_mp3)
                            VideoQualityOption.ASK -> stringResource(R.string.quality_ask)
                        }
                        OutlinedButton(
                            onClick = { viewModel.submitQualityChoice(s.computer, option) },
                            modifier = Modifier
                                .fillMaxWidth()
                                .testTag("quality_option_${option.wireValue}")
                        ) {
                            Text(label)
                        }
                    }
                }

                is ShareSheetState.Completed -> {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Icon(
                            Icons.Outlined.CheckCircle,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary
                        )
                        Text(
                            text = if (s.sentToComputerName != null) {
                                stringResource(R.string.share_sent_to_computer, s.sentToComputerName)
                            } else {
                                stringResource(R.string.share_started_on_phone)
                            },
                            style = MaterialTheme.typography.bodyLarge
                        )
                    }
                    Button(
                        onClick = onDismiss,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(stringResource(R.string.action_close))
                    }
                }

                is ShareSheetState.Failed -> {
                    Text(
                        text = s.message,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error
                    )
                    TextButton(onClick = onDismiss) {
                        Text(stringResource(R.string.action_close))
                    }
                }
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}
