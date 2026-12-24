package ke.co.kavangi.dannex.ui.settings

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Laptop
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.SettingsFile
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SnackState
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Settings' groups, each a page of its own (route `settings:<route>`), in the order the main
 * page lists them. [tint] is the tile's colour (null: DDM's accent).
 */
enum class Cat(val route: String, @StringRes val title: Int, val icon: ImageVector, val tint: Color?) {
    SAVING("saving", R.string.settings_cat_saving, Icons.Rounded.Folder, Color(0xFFE59A12)),
    DOWNLOADS("downloads", R.string.settings_cat_downloads, Icons.Rounded.Download, Color(0xFF3B82F6)),
    NETWORK("network", R.string.settings_cat_network, Icons.Rounded.Wifi, Color(0xFF0F9F96)),
    BROWSER("browser", R.string.tab_browser, Icons.Rounded.Public, Color(0xFF2B8FC9)),
    SHARING("sharing", R.string.settings_cat_sharing, Icons.Rounded.ContentPaste, Color(0xFF2EAD6B)),
    COMPUTERS("computers", R.string.settings_computers, Icons.Rounded.Laptop, Color(0xFF4F6BED)),
    TORRENTS("torrents", R.string.settings_torrents, Icons.Rounded.Hub, Color(0xFF7B61FF)),
    PLAYER("player", R.string.settings_player, Icons.Rounded.PlayCircle, Color(0xFFE5484D)),
    NOTIFICATIONS("notifications", R.string.settings_cat_notifications, Icons.Rounded.Notifications, Color(0xFFE8662E)),
    APPEARANCE("appearance", R.string.settings_appearance, Icons.Rounded.Palette, Color(0xFFCB4693)),
    DATA("data", R.string.settings_cat_data, Icons.Rounded.Shield, Color(0xFF5B6380)),
    ABOUT("about", R.string.about_title, Icons.Rounded.Info, null),
    ;

    companion object {
        fun of(route: String): Cat? = entries.firstOrNull { it.route == route }

        /** The main page's cards: groups that belong together, one card each. */
        val CARDS = listOf(
            listOf(SAVING, DOWNLOADS, NETWORK),
            listOf(BROWSER, SHARING, COMPUTERS, TORRENTS),
            listOf(PLAYER, NOTIFICATIONS, APPEARANCE),
            listOf(DATA, ABOUT),
        )
    }
}

/**
 * One setting: its row (drawn with the settings as they are now), where it lives (its group,
 * the section within it, in Advanced or not) and the words Settings' search finds it by: its
 * title, its section's and group's, and [words] (its summary, mostly).
 */
class Item(
    val key: String,
    val cat: Cat,
    @StringRes val title: Int,
    @StringRes val section: Int,
    val advanced: Boolean = false,
    val words: List<Int> = emptyList(),
    /** Whether this phone has it at all (Picture-in-picture needs Android 8, …). */
    val shown: (Context) -> Boolean = { true },
    val row: @Composable (Env) -> Unit,
)

/** Every setting, group by group. */
val CATALOG: List<Item> by lazy { SAVING_ITEMS + DOWNLOAD_ITEMS + NETWORK_ITEMS + BROWSER_ITEMS + SHARING_ITEMS + COMPUTER_ITEMS + TORRENT_ITEMS + PLAYER_ITEMS + NOTIFY_ITEMS + LOOK_ITEMS + DATA_ITEMS + ABOUT_ITEMS }

/** Where a settings page leads. */
class SettingsNav(
    val openPair: () -> Unit,
    val openComputer: (String) -> Unit,
    val openAbout: () -> Unit,
    val openLicenses: () -> Unit,
    val openCat: (Cat) -> Unit,
    val openQueues: () -> Unit = {},
)

/**
 * What a setting's row works with: the settings now, the app, and the ways to change them
 * (in one edit, [set]), to ask something ([ask]), to pick a folder, or to say what was done
 * ([say], a message over the screen's bottom).
 */
class Env(
    val s: Settings,
    val g: Graph,
    val context: Context,
    val fmt: Formats,
    val computers: List<ComputerEntity>,
    val states: Map<String, ComputerState>,
    val nav: SettingsNav,
    private val scope: CoroutineScope,
    private val snacks: SnackState,
    val ask: (Ask) -> Unit,
    val pickFolder: (which: String, at: Uri?) -> Unit,
    val exportSettings: () -> Unit,
    val importSettings: () -> Unit,
) {
    fun set(change: (Settings) -> Settings) {
        scope.launch { g.settings.update(change) }
    }

    fun launch(block: suspend CoroutineScope.() -> Unit) = scope.launch(block = block)

    fun say(text: String, action: String? = null, onAction: (() -> Unit)? = null) = snacks.show(text, action, onAction)

    fun string(@StringRes id: Int, vararg args: Any): String = context.getString(id, *args)
}

/** What a setting asks before it changes: one of a few, a step on a scale, hours and days… */
sealed interface Ask {
    class Pick<T>(val title: String, val options: List<Pair<T, String>>, val selected: T, val note: String? = null, val onPick: (T) -> Unit) : Ask

    class Steps(val title: String, val values: List<Int>, val current: Int, val label: (Int) -> String, val note: String? = null, val onSet: (Int) -> Unit) : Ask

    class Window(val title: String, val start: Int, val end: Int, val days: Int, val note: String? = null, val onSave: (start: Int, end: Int, days: Int) -> Unit) : Ask

    class Many(val title: String, val options: List<Pair<String, String>>, val selected: Set<String>, val note: String? = null, val onSet: (Set<String>) -> Unit) : Ask

    class Text(val title: String, val value: String, val hint: String, val note: String?, val number: Boolean, val check: (String) -> String?, val onSet: (String) -> Unit) : Ask

    class Confirm(val title: String, val text: String, val action: String, val destructive: Boolean = false, val onConfirm: () -> Unit) : Ask

    class Info(val title: String, val text: String) : Ask

    /** Where a kind of file goes: the default, a folder picked, or the memory card. */
    class Folder(val which: String, val title: String, val defaultLabel: String, val note: String? = null) : Ask
}

/** The folders a setting can pick ([Ask.Folder.which] and [Env.pickFolder]). */
object Folders {
    const val DOWNLOADS = "downloads"
    const val RECEIVED = "received"
    const val TORRENTS = "torrents"
    // Otherwise a kind of file (Settings.FOLDER_KINDS).
}

/**
 * The settings pages' common state: the dialog asked, the folder picker, the settings file's
 * export and import. [snacks] is the page's message host.
 */
@Composable
fun rememberEnv(nav: SettingsNav, snacks: SnackState, setAsking: (Ask?) -> Unit): Env {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val s by g.settings.flow.collectAsStateWithLifecycle()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val states by g.computers.states.collectAsStateWithLifecycle()
    val fmt = rememberFormats()
    var picking by rememberSaveable { mutableStateOf<String?>(null) }
    val noPath = stringResource(R.string.torrent_folder_no_path_title)
    val noPathText = stringResource(R.string.torrent_folder_no_path_text)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        val which = picking
        picking = null
        if (uri == null || which == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        val label = DocumentFile.fromTreeUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty()
        val u = uri.toString()
        scope.launch {
            when (which) {
                Folders.DOWNLOADS -> g.settings.setFolder(u, label)
                Folders.RECEIVED -> g.settings.setReceived(u, label)
                // Torrents need a path for each file: a folder without one (a memory card's,
                // most of the time) is said, and the setting stays as it was.
                Folders.TORRENTS -> if (g.storage.folderAt(u).treeUri == null) {
                    g.settings.update { it.copy(torrentUri = u, torrentLabel = label) }
                } else {
                    setAsking(Ask.Info(noPath, noPathText))
                }
                else -> g.settings.setKindFolder(which, u, label)
            }
        }
    }
    val exported = stringResource(R.string.settings_exported)
    val exportFailed = stringResource(R.string.settings_export_failed)
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(SettingsFile.export(g.settings.current(), g.browserSettings.current()).toByteArray()) } != null
                }.getOrDefault(false)
            }
            snacks.show(if (ok) exported else exportFailed)
        }
    }
    val imported = stringResource(R.string.settings_imported)
    val notSettings = stringResource(R.string.settings_import_failed)
    val undo = stringResource(R.string.action_undo)
    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val before = g.settings.current()
            val next = withContext(Dispatchers.IO) {
                runCatching {
                    val text = context.contentResolver.openInputStream(uri)?.use { it.readBytes().decodeToString() } ?: return@runCatching null
                    SettingsFile.import(text, before, g.db.computers().all().map { it.caSha256 }.toSet()) to text
                }.getOrNull()
            }
            if (next == null) {
                snacks.show(notSettings)
            } else {
                val (settings, text) = next
                val putBack = g.replaceSettings(settings) { SettingsFile.importBrowser(text, it) }
                applyLanguage(context, settings.language)
                snacks.show(imported, undo) {
                    scope.launch {
                        putBack()
                        applyLanguage(context, before.language)
                    }
                }
            }
        }
    }
    return Env(
        s = s, g = g, context = context, fmt = fmt, computers = computers, states = states, nav = nav, scope = scope, snacks = snacks,
        ask = { setAsking(it) },
        pickFolder = { which, at ->
            picking = which
            picker.launch(at)
        },
        exportSettings = { exporter.launch("dannex-settings.json") },
        importSettings = { importer.launch(arrayOf("application/json", "text/plain", "application/octet-stream")) },
    )
}

/** The app's language as [tag] says (empty: the phone's), when it isn't already. */
internal fun applyLanguage(context: Context, tag: String) {
    if (ke.co.kavangi.dannex.core.AppLanguage.current(context) == tag) return
    if (ke.co.kavangi.dannex.core.AppLanguage.set(context, tag)) (context as? android.app.Activity)?.recreate()
}

/**
 * A row whose value is chosen in a dialog: its title, the value under it in the accent colour
 * (One UI's way), the whole row the target.
 */
@Composable
fun ValueRow(title: String, value: String?, enabled: Boolean = true, leading: (@Composable () -> Unit)? = null, onClick: () -> Unit) =
    OneRow(title = title, summary = value, summaryAccent = true, enabled = enabled, leading = leading, onClick = onClick)

/** "Off", or [on] when [value] isn't 0: a limit, a ratio, a time. */
@Composable
fun offOr(value: Int, on: (Int) -> String): String = if (value == 0) stringResource(R.string.ddm_off) else on(value)
