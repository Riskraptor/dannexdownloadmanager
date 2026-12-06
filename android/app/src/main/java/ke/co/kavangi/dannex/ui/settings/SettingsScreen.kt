package ke.co.kavangi.dannex.ui.settings

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings as AndroidSettings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.qualityText
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch
import java.util.Locale

private sealed interface Asking {
    data object Theme : Asking
    data class Target(val kind: String) : Asking
    data object Quality : Asking
    data object Language : Asking
    data object Schedule : Asking
    data class Number(val which: Int) : Asking
}

/** Every setting, in One UI's cards. */
@Composable
fun SettingsScreen(onBack: () -> Unit, openPair: () -> Unit, openComputers: () -> Unit, openAbout: () -> Unit, openLicenses: () -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val s by g.settings.flow.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    var asking by remember { mutableStateOf<Asking?>(null) }
    var torrentWho by remember { mutableStateOf(TorrentDefault.who(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { torrentWho = TorrentDefault.who(context) }
    // Android's own switch for DDM's notifications (asked for on Android 13 and later).
    var notifyAllowed by remember { mutableStateOf(g.notices.allowed()) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { notifyAllowed = g.notices.allowed() }
    val notifyAsk = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        notifyAllowed = ok
        scope.launch { g.settings.setNotifications(true) }
    }
    val update by g.selfUpdate.state.collectAsStateWithLifecycle()
    val off = stringResource(R.string.limit_none)
    val phoneLocale = androidx.core.os.ConfigurationCompat.getLocales(androidx.compose.ui.platform.LocalConfiguration.current)[0] ?: Locale.ROOT

    LargeTitleScreen(title = stringResource(R.string.settings_title), navigation = { ke.co.kavangi.dannex.ui.oneui.BackButton(onBack) }) {
        item(key = "folders-h") { SectionHeader(stringResource(R.string.settings_folders)) }
        item(key = "folders") { FoldersCard(s) }
        item(key = "downloads-h") { SectionHeader(stringResource(R.string.settings_downloads)) }
        item(key = "downloads") {
            Card {
                NavRow(stringResource(R.string.setting_connections), s.connections.toString()) { asking = Asking.Number(0) }
                NavRow(stringResource(R.string.setting_files_at_once), s.filesAtOnce.toString()) { asking = Asking.Number(1) }
                SwitchRow(stringResource(R.string.setting_wifi_only), s.wifiOnly, { v -> scope.launch { g.settings.setWifiOnly(v) } },
                    summary = stringResource(R.string.setting_wifi_only_summary))
                NavRow(stringResource(R.string.setting_speed_limit), if (s.speedLimit == 0) off else fmt.speed(s.speedLimit * 1024L)) {
                    asking = Asking.Number(2)
                }
                NavRow(
                    stringResource(R.string.setting_schedule),
                    if (s.scheduleOn) stringResource(R.string.schedule_window, fmt.timeOfDay(s.scheduleStart), fmt.timeOfDay(s.scheduleEnd))
                    else stringResource(R.string.schedule_any),
                ) { asking = Asking.Schedule }
                SwitchRow(
                    stringResource(R.string.setting_notifications),
                    s.notifications && notifyAllowed,
                    { v ->
                        when {
                            !v -> scope.launch { g.settings.setNotifications(false) }
                            notifyAllowed -> scope.launch { g.settings.setNotifications(true) }
                            Build.VERSION.SDK_INT >= 33 && !s.notifications -> notifyAsk.launch(Manifest.permission.POST_NOTIFICATIONS)
                            else -> {
                                // Turned off in Android's settings (or asked before): only there can it change.
                                scope.launch { g.settings.setNotifications(true) }
                                SystemPages.notifications(context)
                            }
                        }
                    },
                    summary = if (s.notifications && !notifyAllowed) stringResource(R.string.notifications_off_android) else null,
                )
            }
        }
        item(key = "share-h") { SectionHeader(stringResource(R.string.settings_sharing)) }
        item(key = "share") {
            Card {
                SHARE_KINDS.forEach { (kind, title) ->
                    val t = s.targetFor(kind)
                    NavRow(
                        stringResource(title),
                        when (t) {
                            ShareTarget.ASK -> stringResource(R.string.share_target_ask)
                            ShareTarget.PHONE -> stringResource(R.string.target_phone)
                            else -> computers.firstOrNull { it.caSha256 == t }?.name ?: stringResource(R.string.share_target_ask)
                        },
                        leading = if (kind == ShareTarget.KIND_LINK) {
                            { IconBadge(Icons.Rounded.Share, Color(0xFF2EAD6B)) }
                        } else {
                            null
                        },
                    ) { asking = Asking.Target(kind) }
                }
                NavRow(stringResource(R.string.setting_video_quality), qualityText(s.videoQuality)) { asking = Asking.Quality }
            }
        }
        item(key = "torrent-h") { SectionHeader(stringResource(R.string.settings_torrents)) }
        item(key = "torrent") {
            Card {
                NavRow(
                    stringResource(R.string.setting_torrent_default),
                    when (val w = torrentWho) {
                        TorrentDefault.Who.Ddm -> stringResource(R.string.torrent_default_ddm)
                        is TorrentDefault.Who.Other -> stringResource(R.string.torrent_default_other, w.label)
                        TorrentDefault.Who.Asks -> stringResource(R.string.torrent_default_asks)
                    },
                    leading = { IconBadge(Icons.Rounded.Hub, Color(0xFF7B61FF)) },
                ) {
                    val w = torrentWho
                    TorrentDefault.openSettings(context, if (w is TorrentDefault.Who.Other) w.pkg else context.packageName)
                }
                SwitchRow(stringResource(R.string.setting_torrent_mobile), s.torrentMobileData, { v -> scope.launch { g.settings.setTorrentMobileData(v) } },
                    summary = stringResource(R.string.setting_torrent_mobile_summary))
                NavRow(stringResource(R.string.setting_upload_limit), if (s.torrentUploadLimit == 0) off else fmt.speed(s.torrentUploadLimit * 1024L)) {
                    asking = Asking.Number(3)
                }
                SwitchRow(stringResource(R.string.setting_seed), s.torrentSeed, { v -> scope.launch { g.settings.setTorrentSeed(v) } },
                    summary = stringResource(R.string.setting_seed_summary))
            }
        }
        item(key = "player-h") { SectionHeader(stringResource(R.string.settings_player)) }
        item(key = "player") {
            Card {
                NavRow(
                    stringResource(R.string.setting_subtitles),
                    s.subtitleLanguage.ifEmpty { phoneLocale.language }.let { Locale.forLanguageTag(it).getDisplayLanguage(phoneLocale) },
                    leading = { IconBadge(Icons.Rounded.PlayCircle, Color(0xFFE5484D)) },
                ) { asking = Asking.Language }
                SwitchRow(stringResource(R.string.setting_background_audio), s.backgroundAudio, { v -> scope.launch { g.settings.setBackgroundAudio(v) } },
                    summary = stringResource(R.string.setting_background_audio_summary))
                SwitchRow(stringResource(R.string.setting_pip), s.pictureInPicture, { v -> scope.launch { g.settings.setPictureInPicture(v) } },
                    summary = stringResource(R.string.setting_pip_summary))
                SwitchRow(stringResource(R.string.setting_resume), s.resumePlayback, { v -> scope.launch { g.settings.setResumePlayback(v) } })
                SwitchRow(stringResource(R.string.setting_next_episode), s.autoNextEpisode, { v -> scope.launch { g.settings.setAutoNextEpisode(v) } })
                SwitchRow(stringResource(R.string.setting_wide_landscape), s.wideLandscape, { v -> scope.launch { g.settings.setWideLandscape(v) } },
                    summary = stringResource(R.string.setting_wide_landscape_summary))
            }
        }
        item(key = "computers-h") { SectionHeader(stringResource(R.string.settings_computers)) }
        item(key = "computers") {
            Card {
                NavRow(
                    stringResource(R.string.setting_paired),
                    androidx.compose.ui.res.pluralStringResource(R.plurals.computers_count, computers.size, computers.size),
                    leading = { IconBadge(Icons.Rounded.Computer, Color(0xFF3B82F6)) },
                    onClick = openComputers,
                )
                NavRow(stringResource(R.string.action_pair_another), null, onClick = openPair)
            }
        }
        item(key = "look-h") { SectionHeader(stringResource(R.string.settings_appearance)) }
        item(key = "look") {
            Card {
                NavRow(
                    stringResource(R.string.setting_theme),
                    stringResource(themeName(s.theme)),
                    leading = { IconBadge(Icons.Rounded.DarkMode, Color(0xFF5B6380)) },
                ) { asking = Asking.Theme }
                NavRow(stringResource(R.string.setting_app_settings), stringResource(R.string.setting_app_settings_summary)) {
                    context.startActivity(
                        Intent(AndroidSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                    )
                }
            }
        }
        item(key = "about") {
            Card {
                NavRow(
                    stringResource(R.string.about_title),
                    stringResource(R.string.about_version, BuildConfig.VERSION_NAME),
                    leading = { IconBadge(Icons.Rounded.Info, Ddm.colors.accent) },
                    onClick = openAbout,
                )
                SwitchRow(
                    stringResource(R.string.setting_check_updates),
                    s.checkUpdates,
                    { v ->
                        scope.launch { g.settings.setCheckUpdates(v) }
                        if (v) g.lookForUpdate(force = true)
                    },
                    summary = stringResource(R.string.setting_check_updates_summary),
                )
                when (val u = update) {
                    is ke.co.kavangi.dannex.core.SelfUpdate.State.Found ->
                        NavRow(stringResource(R.string.update_available, u.update.version), stringResource(R.string.update_download)) { g.selfUpdate.now() }
                    is ke.co.kavangi.dannex.core.SelfUpdate.State.Ready ->
                        NavRow(stringResource(R.string.update_ready, u.update.version), stringResource(R.string.update_ready_text)) { g.selfUpdate.now() }
                    is ke.co.kavangi.dannex.core.SelfUpdate.State.Getting ->
                        NavRow(stringResource(R.string.update_getting, u.update.version), "") {}
                    else -> Unit
                }
            }
        }
    }

    when (val a = asking) {
        Asking.Theme -> Choice(stringResource(R.string.setting_theme), ThemeChoice.entries.map { it to stringResource(themeName(it)) }, s.theme,
            onDismiss = { asking = null }) { scope.launch { g.settings.setTheme(it) } }
        is Asking.Target -> Choice(
            stringResource(SHARE_KINDS.first { it.first == a.kind }.second),
            listOf(ShareTarget.ASK to stringResource(R.string.share_target_ask)) +
                (if (a.kind == ShareTarget.KIND_FILES) emptyList() else listOf(ShareTarget.PHONE to stringResource(R.string.target_phone))) +
                computers.map { it.caSha256 to it.name },
            s.targetFor(a.kind),
            onDismiss = { asking = null },
        ) { scope.launch { g.settings.setTargetFor(a.kind, it) } }
        Asking.Quality -> Choice(stringResource(R.string.setting_video_quality), VideoQuality.entries.map { it to qualityText(it) }, s.videoQuality,
            onDismiss = { asking = null }) { scope.launch { g.settings.setVideoQuality(it) } }
        Asking.Language -> {
            val langs = listOf("") + listOf("en", "fr", "de", "es", "pt", "it", "ar", "sw", "ru", "zh", "ja", "ko", "hi", "tr", "nl", "pl")
            Choice(
                stringResource(R.string.setting_subtitles),
                langs.map { it to if (it.isEmpty()) stringResource(R.string.language_phone) else Locale.forLanguageTag(it).getDisplayLanguage(phoneLocale) },
                s.subtitleLanguage,
                onDismiss = { asking = null },
            ) { scope.launch { g.settings.setSubtitleLanguage(it) } }
        }
        Asking.Schedule -> ScheduleDialog(s, onDismiss = { asking = null }) { on, start, end ->
            scope.launch { g.settings.setSchedule(on, start, end) }
            if (!on) ke.co.kavangi.dannex.core.Schedule.cancel(context)
        }
        is Asking.Number -> NumberDialog(a.which, s, onDismiss = { asking = null }) { v ->
            scope.launch {
                when (a.which) {
                    0 -> g.settings.setConnections(v)
                    1 -> g.settings.setFilesAtOnce(v)
                    2 -> g.settings.setSpeedLimit(v)
                    else -> g.settings.setTorrentUploadLimit(v)
                }
            }
        }
        null -> Unit
    }
}

/** The kinds of things shared to DDM, each remembered where it goes. */
private val SHARE_KINDS = listOf(
    ShareTarget.KIND_LINK to R.string.setting_share_target,
    ShareTarget.KIND_VIDEO to R.string.setting_share_videos,
    ShareTarget.KIND_TORRENT to R.string.setting_share_torrents,
    ShareTarget.KIND_FILES to R.string.setting_share_files,
)

private fun themeName(t: ThemeChoice) = when (t) {
    ThemeChoice.SYSTEM -> R.string.theme_system
    ThemeChoice.LIGHT -> R.string.theme_light
    ThemeChoice.DARK -> R.string.theme_dark
}


/** One of a few choices, each a radio row; picking one closes it. */
@Composable
fun <T> Choice(title: String, options: List<Pair<T, String>>, selected: T, onDismiss: () -> Unit, onPick: (T) -> Unit) {
    OneDialog(onDismiss = onDismiss, title = title, buttons = listOf(DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss))) {
        options.forEach { (value, label) ->
            Row(
                Modifier.fillMaxWidth().selectable(selected = value == selected, role = Role.RadioButton) {
                    onPick(value)
                    onDismiss()
                }.padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(
                    selected = value == selected,
                    onClick = null,
                    colors = RadioButtonDefaults.colors(selectedColor = Ddm.colors.accent),
                    modifier = Modifier.padding(12.dp),
                )
                Text(label, style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

/** A number chosen with a slider: connections, files at once, a speed limit (0: none). */
@Composable
private fun NumberDialog(which: Int, s: Settings, onDismiss: () -> Unit, onSet: (Int) -> Unit) {
    val fmt = rememberFormats()
    val (title, range, start) = when (which) {
        0 -> Triple(stringResource(R.string.setting_connections), 1f..Settings.MAX_CONNECTIONS.toFloat(), s.connections)
        1 -> Triple(stringResource(R.string.setting_files_at_once), 1f..Settings.MAX_FILES_AT_ONCE.toFloat(), s.filesAtOnce)
        2 -> Triple(stringResource(R.string.setting_speed_limit), 0f..LIMITS.lastIndex.toFloat(), LIMITS.indexOfFirst { it >= s.speedLimit }.coerceAtLeast(0))
        else -> Triple(stringResource(R.string.setting_upload_limit), 0f..LIMITS.lastIndex.toFloat(), LIMITS.indexOfFirst { it >= s.torrentUploadLimit }.coerceAtLeast(0))
    }
    var v by remember { mutableFloatStateOf(start.toFloat()) }
    LaunchedEffect(which) { v = start.toFloat() }
    val value = v.toInt()
    val shown = when (which) {
        0, 1 -> value.toString()
        else -> LIMITS[value].let { if (it == 0) stringResource(R.string.limit_none) else fmt.speed(it * 1024L) }
    }
    OneDialog(
        onDismiss = onDismiss,
        title = title,
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss),
            DialogButton(stringResource(R.string.action_save)) {
                onSet(if (which >= 2) LIMITS[value] else value)
                onDismiss()
            },
        ),
    ) {
        Text(shown, style = MaterialTheme.typography.headlineSmall, color = Ddm.colors.accent, modifier = Modifier.padding(vertical = 8.dp))
        Slider(
            value = v,
            onValueChange = { v = it },
            valueRange = range,
            steps = (range.endInclusive - range.start).toInt() - 1,
            colors = SliderDefaults.colors(thumbColor = Ddm.colors.accent, activeTrackColor = Ddm.colors.accent, inactiveTrackColor = Ddm.colors.track),
        )
    }
}

/** Speed limits offered, KB/s (0: none). */
private val LIMITS = listOf(0, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768)
