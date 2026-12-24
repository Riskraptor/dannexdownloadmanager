package ke.co.kavangi.dannex.ui.settings

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Caches
import ke.co.kavangi.dannex.core.SelfUpdate
import ke.co.kavangi.dannex.core.SupportReport
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import java.io.File

/** The cache's files that can go now (an update being fetched or ready is kept). */
private suspend fun clearable(e: Env): List<File> = withContext(Dispatchers.IO) {
    // Copies any send in the list still points to (Try again needs them) stay.
    val inUse = e.g.db.uploads().observe().first().mapNotNull { u -> u.uri.takeIf { it.startsWith("file:") }?.let { android.net.Uri.parse(it).path } }.toSet()
    val updating = e.g.selfUpdate.state.value.let { it is SelfUpdate.State.Getting || it is SelfUpdate.State.Ready }
    Caches.clearable(e.context.cacheDir, inUse, if (updating) Caches.KEEP + "update" else Caches.KEEP)
}

/** Finished downloads in the list now, and clearing them (the files stay). */
@Composable
private fun ClearFinishedRow(e: Env) {
    var asked by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { asked++ }
    val count by produceState(-1, asked) { value = withContext(Dispatchers.IO) { e.g.db.downloads().finishedCount() } }
    val title = stringResource(R.string.setting_clear_finished)
    val text = stringResource(R.string.setting_clear_finished_text)
    val cleared = stringResource(R.string.setting_clear_finished_done)
    OneRow(
        title,
        summary = when {
            count < 0 -> null
            count == 0 -> stringResource(R.string.setting_clear_finished_none)
            else -> pluralStringResource(R.plurals.setting_clear_finished_count, count, count)
        },
        enabled = count > 0,
        onClick = {
            e.ask(Ask.Confirm(title, text, e.string(R.string.action_clear), destructive = true) {
                e.launch {
                    withContext(Dispatchers.IO) { e.g.db.downloads().clearFinished() }
                    asked++
                    e.say(cleared)
                }
            })
        },
    )
}

/** The cache's leftovers: their size, and clearing them. */
@Composable
private fun CachesRow(e: Env) {
    var asked by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { asked++ }
    val size by produceState(-1L, asked) { value = Caches.size(clearable(e)) }
    val title = stringResource(R.string.setting_caches)
    val text = stringResource(R.string.setting_caches_text)
    OneRow(
        title,
        summary = when {
            size < 0 -> null
            size == 0L -> stringResource(R.string.setting_caches_none)
            else -> e.fmt.size(size)
        },
        summaryAccent = size > 0,
        enabled = size > 0,
        onClick = {
            e.ask(Ask.Confirm(title, text, e.string(R.string.action_clear), destructive = true) {
                e.launch {
                    val freed = withContext(Dispatchers.IO) { Caches.clear(clearable(e)) }
                    asked++
                    e.say(e.string(R.string.setting_caches_done, e.fmt.size(freed)))
                }
            })
        },
    )
}

private val HISTORY_DAYS = listOf(0, 1, 7, 14, 30, 90, 365)

internal val DATA_ITEMS = listOf(
    Item("history", Cat.DATA, R.string.setting_history, R.string.settings_section_history, words = listOf(R.string.setting_history_note)) { e ->
        val title = stringResource(R.string.setting_history)
        val never = stringResource(R.string.setting_history_never)
        val res = e.context.resources
        // One day has its own words: a plural's "one" also covers other numbers in some languages.
        val label = { v: Int ->
            when (v) {
                0 -> never
                1 -> res.getString(R.string.setting_history_day)
                else -> res.getQuantityString(R.plurals.setting_history_after, v, v)
            }
        }
        val note = stringResource(R.string.setting_history_note)
        ValueRow(title, label(e.s.historyDays)) {
            e.ask(Ask.Steps(title, HISTORY_DAYS, e.s.historyDays, label, note) { v -> e.set { it.copy(historyDays = v) } })
        }
    },
    Item("clear_finished", Cat.DATA, R.string.setting_clear_finished, R.string.settings_section_history, words = listOf(R.string.setting_clear_finished_text)) { e ->
        ClearFinishedRow(e)
    },
    Item("caches", Cat.DATA, R.string.setting_caches, R.string.settings_section_space, words = listOf(R.string.setting_caches_text)) { e -> CachesRow(e) },
    Item("export", Cat.DATA, R.string.setting_export, R.string.settings_section_backup, words = listOf(R.string.setting_export_summary)) { e ->
        OneRow(stringResource(R.string.setting_export), summary = stringResource(R.string.setting_export_summary), onClick = e.exportSettings)
    },
    Item("import", Cat.DATA, R.string.setting_import, R.string.settings_section_backup, words = listOf(R.string.setting_import_summary)) { e ->
        OneRow(stringResource(R.string.setting_import), summary = stringResource(R.string.setting_import_summary), onClick = e.importSettings)
    },
    Item("reset", Cat.DATA, R.string.setting_reset, R.string.settings_section_backup, advanced = true, words = listOf(R.string.setting_reset_summary)) { e ->
        val title = stringResource(R.string.setting_reset)
        val text = stringResource(R.string.setting_reset_text)
        val done = stringResource(R.string.setting_reset_done)
        val undo = stringResource(R.string.action_undo)
        OneRow(title, summary = stringResource(R.string.setting_reset_summary), onClick = {
            e.ask(Ask.Confirm(title, text, e.string(R.string.action_reset), destructive = true) {
                e.launch {
                    val before = e.g.settings.current()
                    val browser = e.g.browserSettings.current()
                    e.g.settings.replace(before.reset())
                    e.g.browserSettings.update { it.reset() }
                    e.say(done, undo) {
                        e.launch {
                            e.g.settings.replace(before)
                            e.g.browserSettings.update { browser }
                        }
                    }
                }
            })
        })
    },
    Item("report", Cat.DATA, R.string.setting_report, R.string.settings_section_support, words = listOf(R.string.setting_report_summary)) { e ->
        OneRow(stringResource(R.string.setting_report), summary = stringResource(R.string.setting_report_summary), onClick = {
            e.launch {
                val text = SupportReport.build(e.g)
                SupportReport.share(e.context, text)
            }
        })
    },
)

/** A newer version found, being fetched, or ready: its row, which fetches or installs it. */
@Composable
private fun UpdateRow(e: Env) {
    when (val u = e.g.selfUpdate.state.collectAsStateWithLifecycle().value) {
        is SelfUpdate.State.Found -> NavRow(stringResource(R.string.update_available, u.update.version), stringResource(R.string.update_download)) { e.g.selfUpdate.now() }
        is SelfUpdate.State.Ready -> NavRow(stringResource(R.string.update_ready, u.update.version), stringResource(R.string.update_ready_text)) { e.g.selfUpdate.now() }
        is SelfUpdate.State.Getting -> OneRow(stringResource(R.string.update_getting, u.update.version))
        else -> Unit
    }
}

internal val ABOUT_ITEMS = listOf(
    Item("about", Cat.ABOUT, R.string.about_title, R.string.about_title, words = listOf(R.string.about_privacy, R.string.about_source)) { e ->
        NavRow(
            stringResource(R.string.about_title),
            stringResource(R.string.about_version, BuildConfig.VERSION_NAME),
            leading = { IconBadge(Icons.Rounded.Info, Ddm.colors.accent) },
            onClick = e.nav.openAbout,
        )
    },
    Item("check_updates", Cat.ABOUT, R.string.setting_check_updates, R.string.about_title, words = listOf(R.string.setting_check_updates_summary)) { e ->
        SwitchRow(
            stringResource(R.string.setting_check_updates),
            e.s.checkUpdates,
            { v ->
                e.set { it.copy(checkUpdates = v) }
                if (v) e.g.lookForUpdate(force = true)
            },
            summary = stringResource(R.string.setting_check_updates_summary),
        )
        UpdateRow(e)
    },
    Item("licenses", Cat.ABOUT, R.string.licenses_title, R.string.about_title, words = listOf(R.string.licenses_subtitle)) { e ->
        NavRow(stringResource(R.string.licenses_title), stringResource(R.string.licenses_subtitle), onClick = e.nav.openLicenses)
    },
)

@Composable
internal fun dataSummary(e: Env): String =
    when (e.s.historyDays) {
        0 -> stringResource(R.string.settings_sum_history_kept)
        1 -> stringResource(R.string.setting_history_day)
        else -> pluralStringResource(R.plurals.setting_history_after, e.s.historyDays, e.s.historyDays)
    }

@Composable
internal fun aboutSummary(): String = stringResource(R.string.about_version, BuildConfig.VERSION_NAME)

