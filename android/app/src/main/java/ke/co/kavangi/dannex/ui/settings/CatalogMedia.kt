package ke.co.kavangi.dannex.ui.settings

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.os.ConfigurationCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.AppLanguage
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.data.Accent
import ke.co.kavangi.dannex.data.DoneActions
import ke.co.kavangi.dannex.data.Motion
import ke.co.kavangi.dannex.data.SubtitleColor
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.player.PlayerPrefs
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.withAccent
import java.text.NumberFormat
import java.util.Locale

/** Languages offered for subtitles and sound (ISO 639-1), the phone's first. */
private val MEDIA_LANGUAGES = listOf("en", "fr", "de", "es", "pt", "it", "ar", "sw", "ru", "zh", "ja", "ko", "hi", "tr", "nl", "pl", "id", "fa", "ur", "bn", "am", "yo", "ha", "uk", "he", "th", "vi")

/** The language the app shows, read so that a change of language recomposes what uses it. */
@Composable
@ReadOnlyComposable
internal fun phoneLocale(): Locale = ConfigurationCompat.getLocales(LocalConfiguration.current)[0] ?: Locale.ROOT

@Composable
private fun languageName(tag: String): String {
    val l = phoneLocale()
    return if (tag.isEmpty()) stringResource(R.string.language_phone) else Locale.forLanguageTag(tag).getDisplayLanguage(l).replaceFirstChar { it.titlecase(l) }
}

@Composable
private fun languageOptions(): List<Pair<String, String>> {
    val l = phoneLocale()
    val phone = stringResource(R.string.language_phone)
    return listOf("" to phone) + MEDIA_LANGUAGES.map { it to Locale.forLanguageTag(it).getDisplayLanguage(l).replaceFirstChar { c -> c.titlecase(l) } }.sortedBy { it.second }
}

@Composable
private fun speedLabel(): (Int) -> String {
    val l = phoneLocale()
    return { v -> "${NumberFormat.getNumberInstance(l).apply { maximumFractionDigits = 2 }.format(v / 100.0)}×" }
}

@Composable
private fun percentLabel(): (Int) -> String {
    val l = phoneLocale()
    return { v -> NumberFormat.getPercentInstance(l).format(v / 100.0) }
}

internal fun subtitleColorName(c: SubtitleColor) = when (c) {
    SubtitleColor.WHITE -> R.string.color_white
    SubtitleColor.YELLOW -> R.string.color_yellow
    SubtitleColor.CYAN -> R.string.color_cyan
    SubtitleColor.GREEN -> R.string.color_green
}

internal val PLAYER_ITEMS = listOf(
    Item("wide_landscape", Cat.PLAYER, R.string.setting_wide_landscape, R.string.settings_section_screen, words = listOf(R.string.setting_wide_landscape_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_wide_landscape), e.s.wideLandscape, { v -> e.set { it.copy(wideLandscape = v) } },
            summary = stringResource(R.string.setting_wide_landscape_summary))
    },
    Item("gestures", Cat.PLAYER, R.string.setting_gestures, R.string.settings_section_screen, words = listOf(R.string.setting_gestures_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_gestures), e.s.playerGestures, { v -> e.set { it.copy(playerGestures = v) } },
            summary = stringResource(R.string.setting_gestures_summary))
    },
    Item("seek", Cat.PLAYER, R.string.setting_seek, R.string.settings_section_screen) { e ->
        val title = stringResource(R.string.setting_seek)
        val label = { v: Int -> e.context.resources.getQuantityString(R.plurals.player_forward_n, v, v) }
        ValueRow(title, label(e.s.seekSeconds)) {
            e.ask(Ask.Steps(title, PlayerPrefs.SEEK_STEPS, e.s.seekSeconds, label) { v -> e.set { it.copy(seekSeconds = v) } })
        }
    },
    Item("resume", Cat.PLAYER, R.string.setting_resume, R.string.settings_section_playing) { e ->
        SwitchRow(stringResource(R.string.setting_resume), e.s.resumePlayback, { v -> e.set { it.copy(resumePlayback = v) } })
    },
    Item("next_episode", Cat.PLAYER, R.string.setting_next_episode, R.string.settings_section_playing) { e ->
        SwitchRow(stringResource(R.string.setting_next_episode), e.s.autoNextEpisode, { v -> e.set { it.copy(autoNextEpisode = v) } })
    },
    Item("speed", Cat.PLAYER, R.string.setting_speed, R.string.settings_section_playing) { e ->
        val title = stringResource(R.string.setting_speed)
        val label = speedLabel()
        ValueRow(title, label(e.s.playbackSpeed)) {
            e.ask(Ask.Steps(title, PlayerPrefs.SPEEDS, e.s.playbackSpeed, label) { v -> e.set { it.copy(playbackSpeed = v) } })
        }
    },
    Item("background_audio", Cat.PLAYER, R.string.setting_background_audio, R.string.settings_section_playing, words = listOf(R.string.setting_background_audio_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_background_audio), e.s.backgroundAudio, { v -> e.set { it.copy(backgroundAudio = v) } },
            summary = stringResource(R.string.setting_background_audio_summary))
    },
    Item("pip", Cat.PLAYER, R.string.setting_pip, R.string.settings_section_playing, words = listOf(R.string.setting_pip_summary),
        // Android 8 brought picture-in-picture.
        shown = { Build.VERSION.SDK_INT >= Build.VERSION_CODES.O }) { e ->
        SwitchRow(stringResource(R.string.setting_pip), e.s.pictureInPicture, { v -> e.set { it.copy(pictureInPicture = v) } }, summary = stringResource(R.string.setting_pip_summary))
    },
    Item("subtitle_language", Cat.PLAYER, R.string.setting_subtitles, R.string.settings_section_subtitles) { e ->
        val title = stringResource(R.string.setting_subtitles)
        val options = languageOptions()
        ValueRow(title, languageName(e.s.subtitleLanguage)) {
            e.ask(Ask.Pick(title, options, e.s.subtitleLanguage) { v -> e.set { it.copy(subtitleLanguage = v) } })
        }
    },
    Item("subtitle_size", Cat.PLAYER, R.string.setting_subtitle_size, R.string.settings_section_subtitles) { e ->
        val title = stringResource(R.string.setting_subtitle_size)
        val label = percentLabel()
        ValueRow(title, label(e.s.subtitleSize)) {
            e.ask(Ask.Steps(title, PlayerPrefs.SUBTITLE_SIZES, e.s.subtitleSize, label) { v -> e.set { it.copy(subtitleSize = v) } })
        }
    },
    Item("subtitle_color", Cat.PLAYER, R.string.setting_subtitle_color, R.string.settings_section_subtitles) { e ->
        val title = stringResource(R.string.setting_subtitle_color)
        val options = SubtitleColor.entries.map { it to stringResource(subtitleColorName(it)) }
        ValueRow(
            title,
            stringResource(subtitleColorName(e.s.subtitleColor)),
            leading = { Box(Modifier.size(28.dp).clip(CircleShape).background(Color(0xFF1B1B1F)), contentAlignment = Alignment.Center) {
                Box(Modifier.size(14.dp).clip(CircleShape).background(Color(e.s.subtitleColor.argb)))
            } },
        ) { e.ask(Ask.Pick(title, options, e.s.subtitleColor) { v -> e.set { it.copy(subtitleColor = v) } }) }
    },
    Item("subtitle_box", Cat.PLAYER, R.string.setting_subtitle_box, R.string.settings_section_subtitles, words = listOf(R.string.setting_subtitle_box_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_subtitle_box), e.s.subtitleBox, { v -> e.set { it.copy(subtitleBox = v) } }, summary = stringResource(R.string.setting_subtitle_box_summary))
    },
    Item("audio_language", Cat.PLAYER, R.string.setting_audio_language, R.string.settings_section_subtitles) { e ->
        val title = stringResource(R.string.setting_audio_language)
        val options = languageOptions()
        ValueRow(title, languageName(e.s.audioLanguage)) {
            e.ask(Ask.Pick(title, options, e.s.audioLanguage) { v -> e.set { it.copy(audioLanguage = v) } })
        }
    },
)

/** Notifications on or off: Android's permission asked for (13 and later) or its page opened. */
@Composable
private fun NotificationsRow(e: Env) {
    var allowed by remember { mutableStateOf(e.g.notices.allowed()) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { allowed = e.g.notices.allowed() }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        allowed = ok
        e.set { it.copy(notifications = true) }
    }
    SwitchRow(
        stringResource(R.string.setting_notifications),
        e.s.notifications && allowed,
        { v ->
            when {
                !v -> e.set { it.copy(notifications = false) }
                allowed -> e.set { it.copy(notifications = true) }
                Build.VERSION.SDK_INT >= 33 && !e.s.notifications -> ask.launch(Manifest.permission.POST_NOTIFICATIONS)
                else -> {
                    // Turned off in Android's settings (or asked before): only there can it change.
                    e.set { it.copy(notifications = true) }
                    SystemPages.notifications(e.context)
                }
            }
        },
        summary = if (e.s.notifications && !allowed) stringResource(R.string.notifications_off_android) else null,
    )
}

private fun kindItem(key: String, title: Int, summary: Int, get: (ke.co.kavangi.dannex.data.Settings) -> Boolean, put: (ke.co.kavangi.dannex.data.Settings, Boolean) -> ke.co.kavangi.dannex.data.Settings) =
    Item(key, Cat.NOTIFICATIONS, title, R.string.settings_section_kinds, words = listOf(summary)) { e ->
        SwitchRow(stringResource(title), get(e.s), { v -> e.set { put(it, v) } }, summary = stringResource(summary), enabled = e.s.notifications)
    }

internal fun doneActionsName(d: DoneActions) = when (d) {
    DoneActions.OPEN_SHARE -> R.string.done_actions_open_share
    DoneActions.OPEN -> R.string.done_actions_open
    DoneActions.NONE -> R.string.done_actions_none
}

internal val NOTIFY_ITEMS = listOf(
    Item("notifications", Cat.NOTIFICATIONS, R.string.setting_notifications, R.string.settings_section_kinds, words = listOf(R.string.notifications_off_android)) { e -> NotificationsRow(e) },
    kindItem("notify_progress", R.string.setting_notify_progress, R.string.setting_notify_progress_summary, { it.notifyProgress }) { s, v -> s.copy(notifyProgress = v) },
    kindItem("notify_done", R.string.setting_notify_done, R.string.setting_notify_done_summary, { it.notifyDone }) { s, v -> s.copy(notifyDone = v) },
    kindItem("notify_received", R.string.setting_notify_received, R.string.setting_notify_received_summary, { it.notifyReceived }) { s, v -> s.copy(notifyReceived = v) },
    kindItem("notify_failed", R.string.setting_notify_failed, R.string.setting_notify_failed_summary, { it.notifyFailed }) { s, v -> s.copy(notifyFailed = v) },
    Item("notify_sound", Cat.NOTIFICATIONS, R.string.setting_notify_sound, R.string.settings_section_alerts) { e ->
        SwitchRow(stringResource(R.string.setting_notify_sound), e.s.notifySound, { v -> e.set { it.copy(notifySound = v) } }, enabled = e.s.notifications)
    },
    Item("notify_vibrate", Cat.NOTIFICATIONS, R.string.setting_notify_vibrate, R.string.settings_section_alerts) { e ->
        SwitchRow(stringResource(R.string.setting_notify_vibrate), e.s.notifyVibrate, { v -> e.set { it.copy(notifyVibrate = v) } }, enabled = e.s.notifications)
    },
    Item("done_actions", Cat.NOTIFICATIONS, R.string.setting_done_actions, R.string.settings_section_alerts, words = listOf(R.string.done_actions_open_share)) { e ->
        val title = stringResource(R.string.setting_done_actions)
        val options = DoneActions.entries.map { it to stringResource(doneActionsName(it)) }
        ValueRow(title, stringResource(doneActionsName(e.s.doneActions)), enabled = e.s.notifications && e.s.notifyDone) {
            e.ask(Ask.Pick(title, options, e.s.doneActions) { v -> e.set { it.copy(doneActions = v) } })
        }
    },
    Item("android_notifications", Cat.NOTIFICATIONS, R.string.setting_android_notifications, R.string.settings_section_alerts, advanced = true,
        words = listOf(R.string.setting_android_notifications_summary)) { e ->
        NavRow(stringResource(R.string.setting_android_notifications), stringResource(R.string.setting_android_notifications_summary)) { SystemPages.notifications(e.context) }
    },
)

internal fun themeName(t: ThemeChoice) = when (t) {
    ThemeChoice.SYSTEM -> R.string.theme_system
    ThemeChoice.LIGHT -> R.string.theme_light
    ThemeChoice.DARK -> R.string.theme_dark
}

internal fun motionName(m: Motion) = when (m) {
    Motion.SYSTEM -> R.string.theme_system
    Motion.REDUCED -> R.string.motion_reduced
    Motion.FULL -> R.string.motion_full
}

internal fun accentName(a: Accent) = when (a) {
    Accent.BLUE -> R.string.accent_blue
    Accent.AMBER -> R.string.accent_amber
    Accent.PLUM -> R.string.accent_plum
    Accent.GREEN -> R.string.accent_green
    Accent.EMBER -> R.string.accent_ember
}

/** The accent colours side by side, the chosen one ringed and ticked; one tap picks another. */
@Composable
private fun AccentRow(e: Env) {
    val c = Ddm.colors
    val haptics = LocalHapticFeedback.current
    // Each accent on this theme's own colours (the ones shown now already carry the chosen accent).
    val base = if (c.dark) ke.co.kavangi.dannex.ui.theme.DarkColors else ke.co.kavangi.dannex.ui.theme.LightColors
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp)) {
        Text(stringResource(R.string.setting_accent), style = MaterialTheme.typography.titleMedium, color = c.text)
        Text(stringResource(accentName(e.s.accent)), style = MaterialTheme.typography.bodyMedium, color = c.accent)
        Row(Modifier.fillMaxWidth().padding(top = 10.dp).selectableGroup(), horizontalArrangement = Arrangement.SpaceBetween) {
            Accent.entries.forEach { a ->
                val ink = withAccent(base, a).accent
                val on = a == e.s.accent
                val ring by animateDpAsState(if (on) 3.dp else 0.dp, label = "accent-ring")
                val name = stringResource(accentName(a))
                Box(
                    Modifier.size(48.dp).clip(CircleShape)
                        .selectable(selected = on, role = Role.RadioButton) {
                            haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                            e.set { it.copy(accent = a) }
                        }
                        .semantics { contentDescription = name },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier.size(40.dp).border(ring, ink, CircleShape).padding(ring + 2.dp).clip(CircleShape).background(ink),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (on) Icon(Icons.Rounded.Check, contentDescription = null, tint = withAccent(base, a).onAccent, modifier = Modifier.size(18.dp))
                    }
                }
            }
        }
    }
}

internal val LOOK_ITEMS = listOf(
    Item("theme", Cat.APPEARANCE, R.string.setting_theme, R.string.settings_section_look, words = listOf(R.string.theme_dark, R.string.theme_light)) { e ->
        val title = stringResource(R.string.setting_theme)
        val options = ThemeChoice.entries.map { it to stringResource(themeName(it)) }
        ValueRow(title, stringResource(themeName(e.s.theme))) { e.ask(Ask.Pick(title, options, e.s.theme) { v -> e.set { it.copy(theme = v) } }) }
    },
    Item("accent", Cat.APPEARANCE, R.string.setting_accent, R.string.settings_section_look, words = listOf(R.string.accent_blue, R.string.accent_amber, R.string.accent_plum, R.string.accent_green, R.string.accent_ember)) { e ->
        AccentRow(e)
    },
    Item("compact", Cat.APPEARANCE, R.string.setting_compact, R.string.settings_section_look, words = listOf(R.string.setting_compact_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_compact), e.s.compact, { v -> e.set { it.copy(compact = v) } }, summary = stringResource(R.string.setting_compact_summary))
    },
    Item("motion", Cat.APPEARANCE, R.string.setting_motion, R.string.settings_section_look, words = listOf(R.string.motion_reduced)) { e ->
        val title = stringResource(R.string.setting_motion)
        val options = Motion.entries.map { it to stringResource(motionName(it)) }
        val note = stringResource(R.string.setting_motion_note)
        ValueRow(title, stringResource(motionName(e.s.motion))) { e.ask(Ask.Pick(title, options, e.s.motion, note) { v -> e.set { it.copy(motion = v) } }) }
    },
    Item("language", Cat.APPEARANCE, R.string.setting_language, R.string.settings_section_language, words = listOf(R.string.language_phone)) { e ->
        val title = stringResource(R.string.setting_language)
        val phone = stringResource(R.string.language_phone)
        val current = remember(e.s.language) { AppLanguage.current(e.context) }
        val options = remember { listOf("" to phone) + AppLanguage.available(e.context).map { it to AppLanguage.nameOf(it) }.sortedBy { it.second.lowercase() } }
        ValueRow(title, if (current.isEmpty()) phone else AppLanguage.nameOf(current)) {
            e.ask(Ask.Pick(title, options, current) { v ->
                e.set { it.copy(language = v) }
                applyLanguage(e.context, v)
            })
        }
    },
    Item("app_settings", Cat.APPEARANCE, R.string.setting_app_settings, R.string.settings_section_language, advanced = true, words = listOf(R.string.setting_app_settings_summary)) { e ->
        NavRow(stringResource(R.string.setting_app_settings), stringResource(R.string.setting_app_settings_summary)) { SystemPages.appDetails(e.context) }
    },
)

@Composable
internal fun playerSummary(e: Env): String = listOf(
    speedLabel()(e.s.playbackSpeed),
    e.context.getString(R.string.settings_sum_skip, e.s.seekSeconds),
    stringResource(R.string.settings_sum_subtitles, percentLabel()(e.s.subtitleSize)),
).joinToString(" · ")

@Composable
internal fun notifySummary(e: Env): String {
    if (!e.s.notifications) return stringResource(R.string.ddm_off)
    val n = listOf(e.s.notifyProgress, e.s.notifyDone, e.s.notifyReceived, e.s.notifyFailed).count { it }
    return pluralStringResource(R.plurals.settings_sum_notify, 4, n, 4)
}

@Composable
internal fun lookSummary(e: Env): String {
    val lang = remember(e.s.language) { AppLanguage.current(e.context) }
    return listOf(
        stringResource(themeName(e.s.theme)),
        stringResource(accentName(e.s.accent)),
        if (lang.isEmpty()) stringResource(R.string.language_phone) else AppLanguage.nameOf(lang),
    ).joinToString(" · ")
}
