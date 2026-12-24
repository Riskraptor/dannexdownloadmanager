package ke.co.kavangi.dannex.ui.settings

import android.os.Environment
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.BatteryAlert
import androidx.compose.material.icons.rounded.BatteryFull
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.phone.KeepRunningSheet
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.text.DateFormatSymbols

private const val MB = 1024L * 1024L

/** Speed limits offered, KB/s (0: none). */
internal val LIMITS = listOf(0, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768)

/** The label of a speed limit (KB/s, 0: none). */
@Composable
fun limitLabel(e: Env): (Int) -> String {
    val none = stringResource(R.string.limit_none)
    return { v -> if (v == 0) none else e.fmt.speed(v * 1024L) }
}

/** "Every day", "Weekdays", or the days themselves ("Mon, Wed, Fri"). */
@Composable
fun daysText(days: Int): String = when (days and Days.ALL) {
    Days.ALL -> stringResource(R.string.days_every)
    Days.WEEKDAYS -> stringResource(R.string.days_weekdays)
    Days.WEEKEND -> stringResource(R.string.days_weekend)
    else -> {
        val locale = phoneLocale()
        val short = DateFormatSymbols.getInstance(locale).shortWeekdays
        (0 until 7).filter { Days.has(days, it) }.joinToString(", ") { short[(it + 1) % 7 + 1] }
    }
}

/** "01:00 – 07:00 · Every day". */
@Composable
fun windowText(e: Env, start: Int, end: Int, days: Int): String =
    stringResource(R.string.settings_window_days, stringResource(R.string.schedule_window, e.fmt.timeOfDay(start), e.fmt.timeOfDay(end)), daysText(days))

/** Where files of [kind] go now, as the person would look for them. */
@Composable
private fun kindPlace(e: Env, kind: String): String {
    e.s.kindFolders[kind]?.let { return it.second }
    val top = when (kind) {
        "video" -> Environment.DIRECTORY_MOVIES
        "music" -> Environment.DIRECTORY_MUSIC
        "pictures" -> Environment.DIRECTORY_PICTURES
        "documents" -> Environment.DIRECTORY_DOCUMENTS
        else -> null
    }
    return if (e.s.sortByKind && e.s.folderUri.isEmpty() && top != null) "$top/Dannex" else stringResource(R.string.folder_same_as_downloads)
}

@Composable
private fun KindFolderRow(e: Env, kind: String, title: Int) {
    val t = stringResource(title)
    val same = stringResource(R.string.folder_use_same)
    ValueRow(t, kindPlace(e, kind)) { e.ask(Ask.Folder(kind, t, same)) }
}

private fun kindItem(kind: String, title: Int) = Item("folder_$kind", Cat.SAVING, title, R.string.settings_section_by_kind, words = listOf(R.string.setting_sort_by_kind)) { e ->
    KindFolderRow(e, kind, title)
}

internal val SAVING_ITEMS = listOf(
    Item("folder", Cat.SAVING, R.string.setting_folder, R.string.settings_section_folders, words = listOf(R.string.folder_choose_text)) { e ->
        val lost = remember(e.s) { e.g.storage.lostFolders(e.s) }
        if (lost.isNotEmpty()) {
            OneRow(
                title = stringResource(R.string.folder_lost_title, lost.joinToString(", ")),
                summary = stringResource(R.string.folder_lost_text),
                leading = { IconBadge(Icons.Rounded.Warning, Ddm.colors.bad) },
            )
        }
        val title = stringResource(R.string.setting_folder)
        val default = stringResource(R.string.setting_folder_default)
        ValueRow(title, e.s.folderLabel.ifEmpty { default }) { e.ask(Ask.Folder(Folders.DOWNLOADS, title, default)) }
    },
    Item("ask_folder", Cat.SAVING, R.string.setting_ask_folder, R.string.settings_section_folders, words = listOf(R.string.setting_ask_folder_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_ask_folder), e.s.askFolder, { v -> e.set { it.copy(askFolder = v) } }, summary = stringResource(R.string.setting_ask_folder_summary))
    },
    Item("sort_by_kind", Cat.SAVING, R.string.setting_sort_by_kind, R.string.settings_section_by_kind, words = listOf(R.string.setting_sort_by_kind_summary)) { e ->
        SwitchRow(
            stringResource(R.string.setting_sort_by_kind),
            e.s.sortByKind,
            { v -> e.set { it.copy(sortByKind = v) } },
            summary = stringResource(if (e.s.folderUri.isEmpty()) R.string.setting_sort_by_kind_summary else R.string.setting_sort_by_kind_picked),
        )
    },
    kindItem("video", R.string.setting_videos_folder),
    kindItem("music", R.string.setting_music_folder),
    kindItem("pictures", R.string.setting_pictures_folder),
    kindItem("documents", R.string.setting_documents_folder),
    kindItem("apps", R.string.setting_apps_folder),
    Item("duplicates", Cat.SAVING, R.string.setting_duplicates, R.string.settings_section_names, words = listOf(R.string.duplicates_rename, R.string.duplicates_replace)) { e ->
        val names = Duplicates.entries.map { it to stringResource(duplicatesName(it)) }
        val title = stringResource(R.string.setting_duplicates)
        ValueRow(title, stringResource(duplicatesName(e.s.duplicates))) {
            e.ask(Ask.Pick(title, names, e.s.duplicates) { v -> e.set { it.copy(duplicates = v) } })
        }
    },
    Item("min_free", Cat.SAVING, R.string.setting_min_free, R.string.settings_section_names, advanced = true, words = listOf(R.string.setting_min_free_note)) { e ->
        val title = stringResource(R.string.setting_min_free)
        val nothing = stringResource(R.string.setting_min_free_none)
        val label = { v: Int -> if (v == 0) nothing else e.fmt.size(v * MB) }
        val note = stringResource(R.string.setting_min_free_note)
        ValueRow(title, label(e.s.minFreeMb)) {
            e.ask(Ask.Steps(title, listOf(0, 100, 200, 500, 1000, 2000, 5000), e.s.minFreeMb, label, note) { v -> e.set { it.copy(minFreeMb = v) } })
        }
    },
    Item("keep_partials", Cat.SAVING, R.string.setting_keep_partials, R.string.settings_section_names, advanced = true, words = listOf(R.string.setting_keep_partials_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_keep_partials), e.s.keepPartials, { v -> e.set { it.copy(keepPartials = v) } }, summary = stringResource(R.string.setting_keep_partials_summary))
    },
)

internal fun duplicatesName(d: Duplicates) = when (d) {
    Duplicates.ASK -> R.string.duplicates_ask
    Duplicates.RENAME -> R.string.duplicates_rename
    Duplicates.REPLACE -> R.string.duplicates_replace
    Duplicates.SKIP -> R.string.duplicates_skip
}

internal val DOWNLOAD_ITEMS = listOf(
    Item("connections", Cat.DOWNLOADS, R.string.setting_connections, R.string.settings_section_speed, words = listOf(R.string.setting_connections_note)) { e ->
        val title = stringResource(R.string.setting_connections)
        val note = stringResource(R.string.setting_connections_note)
        ValueRow(title, e.s.connections.toString()) {
            e.ask(Ask.Steps(title, (1..Settings.MAX_CONNECTIONS).toList(), e.s.connections, { it.toString() }, note) { v -> e.set { it.copy(connections = v) } })
        }
    },
    Item("files_at_once", Cat.DOWNLOADS, R.string.setting_files_at_once, R.string.settings_section_speed) { e ->
        val title = stringResource(R.string.setting_files_at_once)
        ValueRow(title, e.s.filesAtOnce.toString()) {
            e.ask(Ask.Steps(title, (1..Settings.MAX_FILES_AT_ONCE).toList(), e.s.filesAtOnce, { it.toString() }) { v -> e.set { it.copy(filesAtOnce = v) } })
        }
    },
    Item("speed_limit", Cat.DOWNLOADS, R.string.setting_speed_limit, R.string.settings_section_speed) { e ->
        val title = stringResource(R.string.setting_speed_limit)
        val label = limitLabel(e)
        ValueRow(title, label(e.s.speedLimit)) {
            e.ask(Ask.Steps(title, LIMITS, e.s.speedLimit, label) { v -> e.set { it.copy(speedLimit = v) } })
        }
    },
    Item("queues", Cat.DOWNLOADS, R.string.queues_title, R.string.settings_section_when, words = listOf(R.string.setting_schedule, R.string.setting_queues_summary)) { e ->
        NavRow(stringResource(R.string.queues_title), summary = stringResource(R.string.setting_queues_summary), onClick = e.nav.openQueues)
    },
    Item("new_queue", Cat.DOWNLOADS, R.string.setting_new_queue, R.string.settings_section_when, words = listOf(R.string.queues_title)) { e ->
        val queues by e.g.queues.list.collectAsStateWithLifecycle()
        val title = stringResource(R.string.setting_new_queue)
        val none = stringResource(R.string.queue_none)
        val options = listOf(Queues.NONE.toInt() to none) + queues.map { it.id.toInt() to it.label(e.context) }
        val chosen = e.s.newQueue.takeIf { v -> options.any { it.first == v } } ?: QueueEntity.MAIN.toInt()
        val note = stringResource(R.string.setting_new_queue_note)
        ValueRow(title, options.first { it.first == chosen }.second) {
            e.ask(Ask.Pick(title, options, chosen, note) { v -> e.set { it.copy(newQueue = v) } })
        }
    },
    Item("limit_on", Cat.DOWNLOADS, R.string.setting_limit_schedule, R.string.settings_section_when, words = listOf(R.string.setting_limit_schedule_summary, R.string.setting_speed_limit)) { e ->
        SwitchRow(stringResource(R.string.setting_limit_schedule), e.s.limitScheduleOn, { v -> e.set { it.copy(limitScheduleOn = v) } },
            summary = stringResource(R.string.setting_limit_schedule_summary))
    },
    Item("limit_times", Cat.DOWNLOADS, R.string.setting_limit_times, R.string.settings_section_when, words = listOf(R.string.setting_speed_limit)) { e ->
        val title = stringResource(R.string.setting_limit_schedule)
        ValueRow(stringResource(R.string.setting_limit_times), windowText(e, e.s.limitStart, e.s.limitEnd, e.s.limitDays), enabled = e.s.limitScheduleOn) {
            e.ask(Ask.Window(title, e.s.limitStart, e.s.limitEnd, e.s.limitDays) { a, b, d -> e.set { it.copy(limitStart = a, limitEnd = b, limitDays = d) } })
        }
    },
    Item("limit_at", Cat.DOWNLOADS, R.string.setting_limit_at_times, R.string.settings_section_when, words = listOf(R.string.setting_speed_limit)) { e ->
        val title = stringResource(R.string.setting_limit_at_times)
        val label = limitLabel(e)
        ValueRow(title, label(e.s.limitScheduledKbps), enabled = e.s.limitScheduleOn) {
            e.ask(Ask.Steps(title, LIMITS.drop(1), e.s.limitScheduledKbps, label) { v -> e.set { it.copy(limitScheduledKbps = v) } })
        }
    },
    Item("retry_count", Cat.DOWNLOADS, R.string.setting_retry_count, R.string.settings_section_retries, advanced = true, words = listOf(R.string.setting_retry_note)) { e ->
        val title = stringResource(R.string.setting_retry_count)
        val never = stringResource(R.string.setting_retry_never)
        val times = e.context.resources
        // Once has its own word: a plural's "one" also covers other numbers in some languages.
        val label = { v: Int ->
            when (v) {
                0 -> never
                1 -> times.getString(R.string.setting_retry_once)
                else -> times.getQuantityString(R.plurals.setting_retry_times, v, v)
            }
        }
        val note = stringResource(R.string.setting_retry_note)
        ValueRow(title, label(e.s.retryCount)) {
            e.ask(Ask.Steps(title, listOf(0, 1, 2, 3, 5, 8, 10, 15, 20), e.s.retryCount, label, note) { v -> e.set { it.copy(retryCount = v) } })
        }
    },
    Item("retry_wait", Cat.DOWNLOADS, R.string.setting_retry_wait, R.string.settings_section_retries, advanced = true) { e ->
        val title = stringResource(R.string.setting_retry_wait)
        val growing = stringResource(R.string.setting_retry_growing)
        val label = { v: Int -> if (v == 0) growing else e.fmt.duration(v.toLong()) }
        ValueRow(title, label(e.s.retryWaitSeconds), enabled = e.s.retryCount > 0) {
            e.ask(Ask.Steps(title, listOf(0, 5, 10, 30, 60, 300, 900), e.s.retryWaitSeconds, label) { v -> e.set { it.copy(retryWaitSeconds = v) } })
        }
    },
)

internal val NETWORK_ITEMS = listOf(
    Item("wifi_only", Cat.NETWORK, R.string.setting_wifi_only, R.string.settings_section_network, words = listOf(R.string.setting_wifi_only_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_wifi_only), e.s.wifiOnly, { v -> e.set { it.copy(wifiOnly = v) } }, summary = stringResource(R.string.setting_wifi_only_summary))
    },
    Item("roaming", Cat.NETWORK, R.string.setting_roaming, R.string.settings_section_network, words = listOf(R.string.setting_roaming_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_roaming), e.s.roaming, { v -> e.set { it.copy(roaming = v) } },
            summary = stringResource(R.string.setting_roaming_summary), enabled = !e.s.wifiOnly)
    },
    Item("resume_network", Cat.NETWORK, R.string.setting_resume_network, R.string.settings_section_network, words = listOf(R.string.setting_resume_network_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_resume_network), e.s.resumeOnNetwork, { v -> e.set { it.copy(resumeOnNetwork = v) } },
            summary = stringResource(R.string.setting_resume_network_summary))
    },
    Item("charging_big", Cat.NETWORK, R.string.setting_charging_big, R.string.settings_section_battery, words = listOf(R.string.setting_charging_big_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_charging_big), e.s.chargingForBig, { v -> e.set { it.copy(chargingForBig = v) } },
            summary = stringResource(R.string.setting_charging_big_summary, e.fmt.size(e.s.bigFileMb * MB)))
    },
    Item("big_file", Cat.NETWORK, R.string.setting_big_file, R.string.settings_section_battery) { e ->
        val title = stringResource(R.string.setting_big_file)
        val label = { v: Int -> e.fmt.size(v * MB) }
        ValueRow(title, label(e.s.bigFileMb), enabled = e.s.chargingForBig) {
            e.ask(Ask.Steps(title, listOf(100, 250, 500, 1024, 2048, 4096, 8192), e.s.bigFileMb, label) { v -> e.set { it.copy(bigFileMb = v) } })
        }
    },
    Item("resume_reboot", Cat.NETWORK, R.string.setting_resume_reboot, R.string.settings_section_battery, words = listOf(R.string.setting_resume_reboot_summary)) { e ->
        SwitchRow(stringResource(R.string.setting_resume_reboot), e.s.resumeAfterReboot, { v -> e.set { it.copy(resumeAfterReboot = v) } },
            summary = stringResource(R.string.setting_resume_reboot_summary))
    },
    Item("battery", Cat.NETWORK, R.string.setting_battery, R.string.settings_section_battery, words = listOf(R.string.setting_battery_restricted, R.string.setting_battery_ok)) { e ->
        BatteryRow(e)
    },
    Item("keep_running", Cat.NETWORK, R.string.keep_title, R.string.settings_section_battery, words = listOf(R.string.keep_summary)) {
        KeepRunningRow()
    },
)

/** What this phone's maker wants allowed for downloads to go on with the screen off, step by step. */
@Composable
private fun KeepRunningRow() {
    var open by rememberSaveable { mutableStateOf(false) }
    NavRow(stringResource(R.string.keep_title), stringResource(R.string.keep_summary)) { open = true }
    if (open) KeepRunningSheet(onDismiss = { open = false })
}

/** Whether Android may stop downloads to save the battery, and the way to allow them. */
@Composable
private fun BatteryRow(e: Env) {
    var restricted by remember { mutableStateOf(SystemPages.batteryRestricted(e.context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { restricted = SystemPages.batteryRestricted(e.context) }
    NavRow(
        stringResource(R.string.setting_battery),
        stringResource(if (restricted) R.string.setting_battery_restricted else R.string.setting_battery_ok),
        leading = { IconBadge(if (restricted) Icons.Rounded.BatteryAlert else Icons.Rounded.BatteryFull, if (restricted) Ddm.colors.bad else Ddm.colors.good) },
    ) { if (restricted) SystemPages.allowBackground(e.context) else SystemPages.appDetails(e.context) }
}

@Composable
internal fun savingSummary(e: Env): String {
    val folder = e.s.folderLabel.ifEmpty { stringResource(R.string.setting_folder_default) }
    return if (e.s.sortByKind && e.s.folderUri.isEmpty()) stringResource(R.string.settings_sum_join, folder, stringResource(R.string.setting_sort_by_kind)) else folder
}

@Composable
internal fun downloadsSummary(e: Env): String = listOf(
    pluralStringResource(R.plurals.settings_sum_connections, e.s.connections, e.s.connections),
    stringResource(R.string.settings_sum_at_once, e.s.filesAtOnce),
    limitLabel(e)(e.s.speedLimit),
).joinToString(" · ")

@Composable
internal fun networkSummary(e: Env): String {
    val net = stringResource(if (e.s.wifiOnly) R.string.setting_wifi_only else R.string.settings_sum_mobile)
    return if (e.s.chargingForBig) stringResource(R.string.settings_sum_join, net, stringResource(R.string.settings_sum_charger)) else net
}
