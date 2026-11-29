package com.example.ui.screens.settings

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.LinkOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.example.R
import com.example.data.DdmSettings
import com.example.data.PairedComputerEntity
import com.example.remote.VideoQualityOption
import com.example.ui.theme.ThemePreference
import com.example.ui.viewmodels.SettingsViewModel
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    viewModel: SettingsViewModel,
    onOpenPair: () -> Unit,
    onOpenAbout: () -> Unit,
    onOpenLicenses: () -> Unit,
    modifier: Modifier = Modifier
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val settings = state.settings
    val context = LocalContext.current

    var showThemeDialog by remember { mutableStateOf(false) }
    var showShareTargetDialog by remember { mutableStateOf(false) }
    var showQualityDialog by remember { mutableStateOf(false) }
    var showSpeedLimitDialog by remember { mutableStateOf(false) }
    var showUploadLimitDialog by remember { mutableStateOf(false) }
    var showSubtitleLangDialog by remember { mutableStateOf(false) }
    var renameTarget by remember { mutableStateOf<PairedComputerEntity?>(null) }
    var renameText by remember { mutableStateOf("") }

    val folderPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri != null) {
            runCatching {
                context.contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                )
            }
            val label = uri.lastPathSegment?.substringAfterLast(':') ?: uri.toString()
            viewModel.setDownloadFolder(uri.toString(), label)
        }
    }

    Scaffold(
        modifier = modifier.fillMaxSize(),
        topBar = {
            TopAppBar(title = { Text(stringResource(R.string.settings_title)) })
        }
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .widthIn(max = 720.dp),
                contentPadding = PaddingValues(bottom = 88.dp)
            ) {
                // Section: Phone Downloads
                item { SectionHeader(stringResource(R.string.settings_section_downloads)) }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_download_folder)) },
                        supportingContent = {
                            Text(
                                settings.downloadFolderLabel.ifBlank {
                                    stringResource(R.string.settings_download_folder_default)
                                }
                            )
                        },
                        modifier = Modifier
                            .clickable { folderPicker.launch(null) }
                            .testTag("setting_download_folder")
                    )
                }
                item {
                    Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(stringResource(R.string.settings_connections_per_file))
                            Text(
                                text = pluralStringResource(
                                    R.plurals.connection_count,
                                    settings.connectionsPerFile,
                                    settings.connectionsPerFile
                                ),
                                color = MaterialTheme.colorScheme.primary
                            )
                        }
                        Slider(
                            value = settings.connectionsPerFile.toFloat(),
                            onValueChange = { viewModel.setConnectionsPerFile(it.roundToInt()) },
                            valueRange = 1f..8f,
                            steps = 6,
                            modifier = Modifier.testTag("slider_connections")
                        )
                    }
                }
                item {
                    Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(stringResource(R.string.settings_max_concurrent))
                            Text(
                                text = settings.maxConcurrentFiles.toString(),
                                color = MaterialTheme.colorScheme.primary
                            )
                        }
                        Slider(
                            value = settings.maxConcurrentFiles.toFloat(),
                            onValueChange = { viewModel.setMaxConcurrentFiles(it.roundToInt()) },
                            valueRange = 1f..5f,
                            steps = 3,
                            modifier = Modifier.testTag("slider_max_concurrent")
                        )
                    }
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_wifi_only)) },
                        supportingContent = { Text(stringResource(R.string.settings_wifi_only_desc)) },
                        trailingContent = {
                            Switch(
                                checked = settings.wifiOnly,
                                onCheckedChange = { viewModel.setWifiOnly(it) },
                                modifier = Modifier.testTag("switch_wifi_only")
                            )
                        }
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_speed_limit)) },
                        supportingContent = {
                            Text(
                                if (settings.speedLimitKbps == 0) {
                                    stringResource(R.string.settings_speed_unlimited)
                                } else {
                                    stringResource(R.string.settings_speed_limit_value, settings.speedLimitKbps)
                                }
                            )
                        },
                        modifier = Modifier
                            .clickable { showSpeedLimitDialog = true }
                            .testTag("setting_speed_limit")
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_notifications)) },
                        supportingContent = { Text(stringResource(R.string.settings_notifications_desc)) },
                        trailingContent = {
                            Switch(
                                checked = settings.notificationsEnabled,
                                onCheckedChange = { viewModel.setNotificationsEnabled(it) },
                                modifier = Modifier.testTag("switch_notifications")
                            )
                        }
                    )
                }

                // Section: Appearance
                item { HorizontalDivider(); SectionHeader(stringResource(R.string.settings_section_appearance)) }
                item {
                    val themeLabel = when (settings.theme) {
                        ThemePreference.SYSTEM -> stringResource(R.string.theme_system)
                        ThemePreference.LIGHT -> stringResource(R.string.theme_light)
                        ThemePreference.DARK -> stringResource(R.string.theme_dark)
                    }
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_theme)) },
                        supportingContent = { Text(themeLabel) },
                        modifier = Modifier
                            .clickable { showThemeDialog = true }
                            .testTag("setting_theme")
                    )
                }

                // Section: Computers & Sharing
                item { HorizontalDivider(); SectionHeader(stringResource(R.string.settings_section_sharing)) }
                state.pairedComputers.forEach { comp ->
                    item(key = "paired_${comp.id}") {
                        ListItem(
                            headlineContent = { Text(comp.name) },
                            supportingContent = { Text("${comp.host}:${comp.port}") },
                            trailingContent = {
                                Row {
                                    IconButton(
                                        onClick = {
                                            renameText = comp.name
                                            renameTarget = comp
                                        }
                                    ) {
                                        Icon(Icons.Outlined.Edit, contentDescription = stringResource(R.string.action_rename))
                                    }
                                    IconButton(onClick = { viewModel.unpairComputer(comp) }) {
                                        Icon(Icons.Outlined.LinkOff, contentDescription = stringResource(R.string.action_unpair))
                                    }
                                }
                            }
                        )
                    }
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.action_pair_computer)) },
                        trailingContent = {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null)
                        },
                        modifier = Modifier
                            .clickable(onClick = onOpenPair)
                            .testTag("setting_pair_another")
                    )
                }
                item {
                    val shareLabel = when (settings.defaultShareTarget) {
                        DdmSettings.SHARE_TARGET_ASK -> stringResource(R.string.share_target_ask)
                        DdmSettings.SHARE_TARGET_PHONE -> stringResource(R.string.target_this_phone)
                        else -> state.pairedComputers.firstOrNull { it.id == settings.defaultShareTarget }?.name
                            ?: stringResource(R.string.share_target_ask)
                    }
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_default_share_target)) },
                        supportingContent = { Text(shareLabel) },
                        modifier = Modifier
                            .clickable { showShareTargetDialog = true }
                            .testTag("setting_share_target")
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_default_quality)) },
                        supportingContent = { Text(qualityLabel(settings.defaultVideoQuality)) },
                        modifier = Modifier
                            .clickable { showQualityDialog = true }
                            .testTag("setting_default_quality")
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_subtitle_language)) },
                        supportingContent = { Text(settings.preferredSubtitleLanguage.uppercase()) },
                        modifier = Modifier
                            .clickable { showSubtitleLangDialog = true }
                            .testTag("setting_subtitle_lang")
                    )
                }

                // Section: Torrents
                item { HorizontalDivider(); SectionHeader(stringResource(R.string.settings_section_torrents)) }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_torrent_mobile_data)) },
                        supportingContent = { Text(stringResource(R.string.settings_torrent_mobile_data_desc)) },
                        trailingContent = {
                            Switch(
                                checked = settings.torrentAllowMobileData,
                                onCheckedChange = { viewModel.setTorrentAllowMobileData(it) },
                                modifier = Modifier.testTag("switch_torrent_mobile")
                            )
                        }
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_torrent_upload_limit)) },
                        supportingContent = {
                            Text(
                                if (settings.torrentUploadLimitKbps == 0) {
                                    stringResource(R.string.settings_speed_unlimited)
                                } else {
                                    stringResource(R.string.settings_speed_limit_value, settings.torrentUploadLimitKbps)
                                }
                            )
                        },
                        modifier = Modifier
                            .clickable { showUploadLimitDialog = true }
                            .testTag("setting_torrent_upload_limit")
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_torrent_seed)) },
                        supportingContent = { Text(stringResource(R.string.settings_torrent_seed_desc)) },
                        trailingContent = {
                            Switch(
                                checked = settings.torrentSeedAfterDone,
                                onCheckedChange = { viewModel.setTorrentSeedAfterDone(it) },
                                modifier = Modifier.testTag("switch_torrent_seed")
                            )
                        }
                    )
                }

                // Section: About & Licenses
                item { HorizontalDivider(); SectionHeader(stringResource(R.string.settings_section_about)) }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_about)) },
                        trailingContent = {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null)
                        },
                        modifier = Modifier
                            .clickable(onClick = onOpenAbout)
                            .testTag("setting_about")
                    )
                }
                item {
                    ListItem(
                        headlineContent = { Text(stringResource(R.string.settings_licenses)) },
                        trailingContent = {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null)
                        },
                        modifier = Modifier
                            .clickable(onClick = onOpenLicenses)
                            .testTag("setting_licenses")
                    )
                }
            }
        }
    }

    if (showThemeDialog) {
        AlertDialog(
            onDismissRequest = { showThemeDialog = false },
            title = { Text(stringResource(R.string.settings_theme)) },
            text = {
                Column {
                    ThemePreference.entries.forEach { pref ->
                        val label = when (pref) {
                            ThemePreference.SYSTEM -> stringResource(R.string.theme_system)
                            ThemePreference.LIGHT -> stringResource(R.string.theme_light)
                            ThemePreference.DARK -> stringResource(R.string.theme_dark)
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    viewModel.setTheme(pref)
                                    showThemeDialog = false
                                }
                        ) {
                            RadioButton(
                                selected = settings.theme == pref,
                                onClick = {
                                    viewModel.setTheme(pref)
                                    showThemeDialog = false
                                }
                            )
                            Text(label)
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showThemeDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }

    if (showShareTargetDialog) {
        AlertDialog(
            onDismissRequest = { showShareTargetDialog = false },
            title = { Text(stringResource(R.string.settings_default_share_target)) },
            text = {
                Column {
                    val options = buildList {
                        add(DdmSettings.SHARE_TARGET_ASK to stringResource(R.string.share_target_ask))
                        add(DdmSettings.SHARE_TARGET_PHONE to stringResource(R.string.target_this_phone))
                        state.pairedComputers.forEach { add(it.id to it.name) }
                    }
                    options.forEach { (id, label) ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            RadioButton(
                                selected = settings.defaultShareTarget == id,
                                onClick = {
                                    viewModel.setDefaultShareTarget(id)
                                    showShareTargetDialog = false
                                }
                            )
                            Text(label)
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showShareTargetDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }

    if (showQualityDialog) {
        AlertDialog(
            onDismissRequest = { showQualityDialog = false },
            title = { Text(stringResource(R.string.settings_default_quality)) },
            text = {
                Column {
                    VideoQualityOption.entries.forEach { q ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            RadioButton(
                                selected = settings.defaultVideoQuality == q,
                                onClick = {
                                    viewModel.setDefaultVideoQuality(q)
                                    showQualityDialog = false
                                }
                            )
                            Text(qualityLabel(q))
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showQualityDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }

    if (showSpeedLimitDialog) {
        SpeedInputDialog(
            title = stringResource(R.string.settings_speed_limit),
            initialValue = settings.speedLimitKbps,
            onDismiss = { showSpeedLimitDialog = false },
            onSave = {
                viewModel.setSpeedLimitKbps(it)
                showSpeedLimitDialog = false
            }
        )
    }

    if (showUploadLimitDialog) {
        SpeedInputDialog(
            title = stringResource(R.string.settings_torrent_upload_limit),
            initialValue = settings.torrentUploadLimitKbps,
            onDismiss = { showUploadLimitDialog = false },
            onSave = {
                viewModel.setTorrentUploadLimitKbps(it)
                showUploadLimitDialog = false
            }
        )
    }

    if (showSubtitleLangDialog) {
        var langText by remember { mutableStateOf(settings.preferredSubtitleLanguage) }
        AlertDialog(
            onDismissRequest = { showSubtitleLangDialog = false },
            title = { Text(stringResource(R.string.settings_subtitle_language)) },
            text = {
                OutlinedTextField(
                    value = langText,
                    onValueChange = { langText = it.take(5) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(onClick = {
                    viewModel.setPreferredSubtitleLanguage(langText)
                    showSubtitleLangDialog = false
                }) {
                    Text(stringResource(R.string.action_confirm))
                }
            },
            dismissButton = {
                TextButton(onClick = { showSubtitleLangDialog = false }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }

    renameTarget?.let { comp ->
        AlertDialog(
            onDismissRequest = { renameTarget = null },
            title = { Text(stringResource(R.string.rename_computer_title)) },
            text = {
                OutlinedTextField(
                    value = renameText,
                    onValueChange = { renameText = it },
                    label = { Text(stringResource(R.string.rename_computer_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(onClick = {
                    viewModel.renameComputer(comp.id, renameText)
                    renameTarget = null
                }) {
                    Text(stringResource(R.string.action_confirm))
                }
            },
            dismissButton = {
                TextButton(onClick = { renameTarget = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            }
        )
    }
}

@Composable
private fun SectionHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleSmall,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 6.dp)
    )
}

@Composable
private fun qualityLabel(option: VideoQualityOption): String = when (option) {
    VideoQualityOption.ASK -> stringResource(R.string.quality_ask)
    VideoQualityOption.BEST -> stringResource(R.string.quality_best)
    VideoQualityOption.Q1080 -> stringResource(R.string.quality_1080)
    VideoQualityOption.Q720 -> stringResource(R.string.quality_720)
    VideoQualityOption.Q480 -> stringResource(R.string.quality_480)
    VideoQualityOption.AUDIO -> stringResource(R.string.quality_audio)
    VideoQualityOption.MP3 -> stringResource(R.string.quality_mp3)
}

@Composable
private fun SpeedInputDialog(
    title: String,
    initialValue: Int,
    onDismiss: () -> Unit,
    onSave: (Int) -> Unit
) {
    var input by remember { mutableStateOf(initialValue.toString()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                value = input,
                onValueChange = { input = it.filter { ch -> ch.isDigit() } },
                singleLine = true,
                suffix = { Text(stringResource(R.string.unit_kbps)) },
                modifier = Modifier.fillMaxWidth()
            )
        },
        confirmButton = {
            Button(onClick = { onSave(input.toIntOrNull() ?: 0) }) {
                Text(stringResource(R.string.action_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        }
    )
}
