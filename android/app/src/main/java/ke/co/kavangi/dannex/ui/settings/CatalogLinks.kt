package ke.co.kavangi.dannex.ui.settings

import android.text.format.DateUtils
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Laptop
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.ClipKinds
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.data.TorrentEncryption
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.torrent.TorrentRules
import ke.co.kavangi.dannex.ui.linkText
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.qualityText
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.util.Locale

private const val MB = 1024L * 1024L

/** The kinds of things shared to DDM, each remembered where it goes. */
private val SHARE_KINDS = listOf(
    ShareTarget.KIND_LINK to R.string.setting_share_target,
    ShareTarget.KIND_VIDEO to R.string.setting_share_videos,
    ShareTarget.KIND_TORRENT to R.string.setting_share_torrents,
    ShareTarget.KIND_FILES to R.string.setting_share_files,
)

private val CLIP_KINDS = listOf(
    ClipKinds.FILES to R.string.clip_kind_files,
    ClipKinds.VIDEOS to R.string.clip_kind_videos,
    ClipKinds.TORRENTS to R.string.clip_kind_torrents,
    ClipKinds.PAGES to R.string.clip_kind_pages,
)

@Composable
private fun targetName(e: Env, t: String): String = when (t) {
    ShareTarget.ASK -> stringResource(R.string.share_target_ask)
    ShareTarget.PHONE -> stringResource(R.string.target_phone)
    else -> e.computers.firstOrNull { it.caSha256 == t }?.name ?: stringResource(R.string.share_target_ask)
}

private fun shareItem(kind: String, title: Int) = Item("share_$kind", Cat.SHARING, title, R.string.settings_sharing, words = listOf(R.string.share_target_ask, R.string.target_phone)) { e ->
    val t = stringResource(title)
    val ask = stringResource(R.string.share_target_ask)
    val phone = stringResource(R.string.target_phone)
    ValueRow(t, targetName(e, e.s.targetFor(kind))) {
        val options = listOf(ShareTarget.ASK to ask) +
            (if (kind == ShareTarget.KIND_FILES) emptyList() else listOf(ShareTarget.PHONE to phone)) +
            e.computers.map { it.caSha256 to it.name }
        e.ask(Ask.Pick(t, options, e.s.targetFor(kind)) { v -> e.launch { e.g.settings.setTargetFor(kind, v) } })
    }
}

@Composable
private fun clipKindsText(e: Env): String {
    val names = CLIP_KINDS.filter { it.first in e.s.clipboardKinds }.map { stringResource(it.second) }
    return if (names.isEmpty()) stringResource(R.string.ddm_off) else names.joinToString(", ")
}

internal val SHARING_ITEMS = listOf(
    Item("clipboard", Cat.SHARING, R.string.setting_clipboard, R.string.settings_section_clipboard, words = listOf(R.string.setting_clipboard_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_clipboard), e.s.clipboardCatch, { v -> e.set { it.copy(clipboardCatch = v) } },
            summary = stringResource(R.string.setting_clipboard_summary))
    },
    Item("clipboard_kinds", Cat.SHARING, R.string.setting_clipboard_kinds, R.string.settings_section_clipboard,
        words = listOf(R.string.clip_kind_files, R.string.clip_kind_videos, R.string.clip_kind_torrents, R.string.clip_kind_pages)) { e ->
        val title = stringResource(R.string.setting_clipboard_kinds)
        val options = CLIP_KINDS.map { it.first to stringResource(it.second) }
        ValueRow(title, clipKindsText(e), enabled = e.s.clipboardCatch) {
            e.ask(Ask.Many(title, options, e.s.clipboardKinds) { v -> e.set { it.copy(clipboardKinds = v) } })
        }
    },
) + SHARE_KINDS.map { (k, t) -> shareItem(k, t) } + listOf(
    Item("video_quality", Cat.SHARING, R.string.setting_video_quality, R.string.settings_sharing) { e ->
        val title = stringResource(R.string.setting_video_quality)
        val options = VideoQuality.entries.map { it to qualityText(it) }
        ValueRow(title, qualityText(e.s.videoQuality)) { e.ask(Ask.Pick(title, options, e.s.videoQuality) { v -> e.set { it.copy(videoQuality = v) } }) }
    },
)

/** Each paired computer (how it is reached now, or since when it is away), and pairing another. */
@Composable
private fun PairedRows(e: Env) {
    val c = Ddm.colors
    if (e.computers.isEmpty()) {
        OneRow(
            stringResource(R.string.settings_no_computer),
            summary = stringResource(R.string.settings_no_computer_text),
            leading = { IconBadge(Icons.Rounded.Laptop, Cat.COMPUTERS.tint ?: c.accent) },
        )
    }
    e.computers.forEach { pc ->
        val state = e.states[pc.caSha256]
        val summary = when {
            state != null -> linkText(state)
            pc.lastSeen > 0 -> stringResource(R.string.computer_away_since, DateUtils.getRelativeTimeSpanString(pc.lastSeen).toString())
            else -> stringResource(R.string.computer_never_reached)
        }
        OneRow(
            pc.name,
            summary = summary,
            leading = { IconBadge(Icons.Rounded.Laptop, Cat.COMPUTERS.tint ?: c.accent) },
            trailing = { Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = c.textSecondary) },
            onClick = { e.nav.openComputer(pc.caSha256) },
        )
    }
    OneRow(
        stringResource(R.string.action_pair_another),
        leading = { IconBadge(Icons.Rounded.Add, c.accent) },
        onClick = e.nav.openPair,
    )
}

internal val COMPUTER_ITEMS = listOf(
    Item("paired", Cat.COMPUTERS, R.string.setting_paired, R.string.setting_paired, words = listOf(R.string.action_pair_another, R.string.action_unpair)) { e -> PairedRows(e) },
    Item("received_folder", Cat.COMPUTERS, R.string.setting_received_folder, R.string.settings_section_receiving, words = listOf(R.string.settings_cat_saving)) { e ->
        val title = stringResource(R.string.setting_received_folder)
        val same = stringResource(R.string.folder_same_as_downloads)
        val useSame = stringResource(R.string.folder_use_same)
        ValueRow(title, e.s.receivedLabel.ifEmpty { same }) { e.ask(Ask.Folder(Folders.RECEIVED, title, useSame)) }
    },
    Item("auto_receive", Cat.COMPUTERS, R.string.setting_auto_receive, R.string.settings_section_receiving, words = listOf(R.string.setting_auto_receive_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_auto_receive), e.s.autoReceive, { v -> e.set { it.copy(autoReceive = v) } },
            summary = stringResource(R.string.setting_auto_receive_summary))
    },
    Item("receive_ask", Cat.COMPUTERS, R.string.setting_receive_ask, R.string.settings_section_receiving, words = listOf(R.string.setting_receive_ask_note)) { e ->
        val title = stringResource(R.string.setting_receive_ask)
        val never = stringResource(R.string.setting_receive_ask_never)
        val over = e.context
        val label = { v: Int -> if (v == 0) never else over.getString(R.string.setting_receive_ask_over, e.fmt.size(v * MB)) }
        val note = stringResource(R.string.setting_receive_ask_note)
        ValueRow(title, label(e.s.receiveAskMb), enabled = e.s.autoReceive) {
            e.ask(Ask.Steps(title, listOf(0, 50, 100, 250, 500, 1024, 4096), e.s.receiveAskMb, label, note) { v -> e.set { it.copy(receiveAskMb = v) } })
        }
    },
    Item("reach_anywhere", Cat.COMPUTERS, R.string.setting_reach_anywhere, R.string.settings_section_connection, words = listOf(R.string.setting_reach_anywhere_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_reach_anywhere), e.s.reachAnywhere, { v -> e.set { it.copy(reachAnywhere = v) } },
            summary = stringResource(R.string.setting_reach_anywhere_summary))
    },
)

/** Who opens magnet links and .torrent files on this phone, and the way to change it. */
@Composable
private fun TorrentDefaultRow(e: Env) {
    var who by remember { mutableStateOf(TorrentDefault.who(e.context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { who = TorrentDefault.who(e.context) }
    NavRow(
        stringResource(R.string.setting_torrent_default),
        when (val w = who) {
            TorrentDefault.Who.Ddm -> stringResource(R.string.torrent_default_ddm)
            is TorrentDefault.Who.Other -> stringResource(R.string.torrent_default_other, w.label)
            TorrentDefault.Who.Asks -> stringResource(R.string.torrent_default_asks)
        },
        leading = { IconBadge(Icons.Rounded.Hub, Cat.TORRENTS.tint ?: Ddm.colors.accent) },
    ) {
        val w = who
        TorrentDefault.openSettings(e.context, if (w is TorrentDefault.Who.Other) w.pkg else e.context.packageName)
    }
}

@Composable
private fun ratioLabel(): (Int) -> String {
    val none = stringResource(R.string.limit_none)
    val locale = Locale.getDefault()
    return { v -> if (v == 0) none else "${String.format(locale, if (v % 100 == 0) "%.0f" else "%.1f", v / 100.0)}×" }
}

internal fun encryptionName(t: TorrentEncryption) = when (t) {
    TorrentEncryption.PREFER -> R.string.encryption_prefer
    TorrentEncryption.REQUIRE -> R.string.encryption_require
    TorrentEncryption.OFF -> R.string.encryption_off
}

internal val TORRENT_ITEMS = listOf(
    Item("torrent_default", Cat.TORRENTS, R.string.setting_torrent_default, R.string.settings_torrents) { e -> TorrentDefaultRow(e) },
    Item("torrent_folder", Cat.TORRENTS, R.string.setting_torrent_folder, R.string.settings_torrents, words = listOf(R.string.torrent_folder_note)) { e ->
        val title = stringResource(R.string.setting_torrent_folder)
        val same = stringResource(R.string.folder_same_as_downloads)
        val note = stringResource(R.string.torrent_folder_note)
        val useSame = stringResource(R.string.folder_use_same)
        ValueRow(title, e.s.torrentLabel.ifEmpty { same }) { e.ask(Ask.Folder(Folders.TORRENTS, title, useSame, note)) }
    },
    Item("torrent_mobile", Cat.TORRENTS, R.string.setting_torrent_mobile, R.string.settings_torrents, words = listOf(R.string.setting_torrent_mobile_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_torrent_mobile), e.s.torrentMobileData, { v -> e.set { it.copy(torrentMobileData = v) } },
            summary = stringResource(R.string.setting_torrent_mobile_summary))
    },
    Item("torrent_down", Cat.TORRENTS, R.string.setting_download_limit, R.string.settings_section_speed) { e ->
        val title = stringResource(R.string.setting_download_limit)
        val label = limitLabel(e)
        ValueRow(title, label(e.s.torrentDownloadLimit)) {
            e.ask(Ask.Steps(title, LIMITS, e.s.torrentDownloadLimit, label) { v -> e.set { it.copy(torrentDownloadLimit = v) } })
        }
    },
    Item("torrent_up", Cat.TORRENTS, R.string.setting_upload_limit, R.string.settings_section_speed) { e ->
        val title = stringResource(R.string.setting_upload_limit)
        val label = limitLabel(e)
        ValueRow(title, label(e.s.torrentUploadLimit)) {
            e.ask(Ask.Steps(title, LIMITS, e.s.torrentUploadLimit, label) { v -> e.set { it.copy(torrentUploadLimit = v) } })
        }
    },
    Item("seed", Cat.TORRENTS, R.string.setting_seed, R.string.settings_section_seeding, words = listOf(R.string.setting_seed_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_seed), e.s.torrentSeed, { v -> e.set { it.copy(torrentSeed = v) } }, summary = stringResource(R.string.setting_seed_summary))
    },
    Item("seed_ratio", Cat.TORRENTS, R.string.setting_seed_ratio, R.string.settings_section_seeding, words = listOf(R.string.setting_seed_ratio_note)) { e ->
        val title = stringResource(R.string.setting_seed_ratio)
        val label = ratioLabel()
        val note = stringResource(R.string.setting_seed_ratio_note)
        ValueRow(title, label(e.s.seedRatio), enabled = e.s.torrentSeed) {
            e.ask(Ask.Steps(title, listOf(0, 50, 100, 150, 200, 300, 500, 1000), e.s.seedRatio, label, note) { v -> e.set { it.copy(seedRatio = v) } })
        }
    },
    Item("seed_time", Cat.TORRENTS, R.string.setting_seed_time, R.string.settings_section_seeding) { e ->
        val title = stringResource(R.string.setting_seed_time)
        val none = stringResource(R.string.limit_none)
        val label = { v: Int -> if (v == 0) none else e.fmt.duration(v * 60L) }
        ValueRow(title, label(e.s.seedMinutes), enabled = e.s.torrentSeed) {
            e.ask(Ask.Steps(title, listOf(0, 30, 60, 120, 360, 720, 1440, 4320, 10080), e.s.seedMinutes, label) { v -> e.set { it.copy(seedMinutes = v) } })
        }
    },
    Item("seed_mobile", Cat.TORRENTS, R.string.setting_seed_mobile, R.string.settings_section_seeding, words = listOf(R.string.setting_seed_mobile_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_seed_mobile), e.s.seedOnMobile, { v -> e.set { it.copy(seedOnMobile = v) } },
            summary = stringResource(R.string.setting_seed_mobile_summary), enabled = e.s.torrentSeed && e.s.torrentMobileData)
    },
    Item("torrent_port", Cat.TORRENTS, R.string.setting_torrent_port, R.string.settings_section_peers, advanced = true, words = listOf(R.string.setting_port_note)) { e ->
        val title = stringResource(R.string.setting_torrent_port)
        val auto = stringResource(R.string.setting_port_auto)
        val error = stringResource(R.string.setting_port_error)
        val note = stringResource(R.string.setting_port_note)
        ValueRow(title, if (e.s.torrentPort == 0) auto else e.s.torrentPort.toString()) {
            e.ask(
                Ask.Text(
                    title, if (e.s.torrentPort == 0) "" else e.s.torrentPort.toString(), auto, note, number = true,
                    check = { t -> if (t.isBlank() || t.trim().toIntOrNull() in TorrentRules.PORTS) null else error },
                ) { t -> e.set { it.copy(torrentPort = t.toIntOrNull() ?: 0) } },
            )
        }
    },
    Item("encryption", Cat.TORRENTS, R.string.setting_encryption, R.string.settings_section_peers, advanced = true,
        words = listOf(R.string.encryption_prefer, R.string.encryption_require)) { e ->
        val title = stringResource(R.string.setting_encryption)
        val options = TorrentEncryption.entries.map { it to stringResource(encryptionName(it)) }
        ValueRow(title, stringResource(encryptionName(e.s.torrentEncryption))) {
            e.ask(Ask.Pick(title, options, e.s.torrentEncryption) { v -> e.set { it.copy(torrentEncryption = v) } })
        }
    },
    Item("dht", Cat.TORRENTS, R.string.setting_dht, R.string.settings_section_peers, advanced = true, words = listOf(R.string.setting_dht_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_dht), e.s.torrentDht, { v -> e.set { it.copy(torrentDht = v) } }, summary = stringResource(R.string.setting_dht_summary))
    },
    Item("sequential", Cat.TORRENTS, R.string.setting_sequential, R.string.settings_section_peers, advanced = true, words = listOf(R.string.setting_sequential_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_sequential), e.s.torrentSequential, { v -> e.set { it.copy(torrentSequential = v) } },
            summary = stringResource(R.string.setting_sequential_summary))
    },
)

@Composable
internal fun sharingSummary(e: Env): String =
    if (e.s.clipboardCatch) stringResource(R.string.settings_sum_clipboard, clipKindsText(e)) else stringResource(R.string.settings_sum_clipboard_off)

@Composable
internal fun computersSummary(e: Env): String {
    val n = pluralStringResource(R.plurals.computers_count, e.computers.size, e.computers.size)
    return if (e.s.reachAnywhere) stringResource(R.string.settings_sum_join, n, stringResource(R.string.settings_sum_anywhere)) else n
}

@Composable
internal fun torrentsSummary(e: Env): String {
    val net = stringResource(if (e.s.torrentMobileData) R.string.settings_sum_mobile else R.string.setting_wifi_only)
    val seed = stringResource(if (e.s.torrentSeed) R.string.settings_sum_seeding else R.string.settings_sum_not_seeding)
    return stringResource(R.string.settings_sum_join, net, seed)
}
