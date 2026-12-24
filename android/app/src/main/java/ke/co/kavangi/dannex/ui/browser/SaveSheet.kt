package ke.co.kavangi.dannex.ui.browser

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Queue
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.AskSave
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.MadeFile
import ke.co.kavangi.dannex.browser.PendingFile
import ke.co.kavangi.dannex.browser.SaveChoice
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.rememberPhoneAsks
import ke.co.kavangi.dannex.ui.share.NameTakenChoice
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** A queue a download can go in (the Downloads page's; none: its line isn't shown). */
@Immutable
data class QueueChoice(val id: Long, val name: String)

/** What the sheet shows of the file. */
@Immutable
data class SaveLook(
    val name: String,
    val size: Long = -1,
    /** Its size is being asked for. */
    val asking: Boolean = false,
    val from: String? = null,
    val folder: String = "",
    /** It answered a form: it may not come a second time. */
    val posted: Boolean = false,
    /** A file the page makes itself: on its way, here, or not given after all. */
    val made: MadeFile.State? = null,
    /** How much of that is here, of 1. */
    val part: Float? = null,
    /** The person said yes, and it is being put in its place. */
    val busy: Boolean = false,
    val failed: Boolean = false,
    val taken: Sent.NameTaken? = null,
    val queues: List<QueueChoice> = emptyList(),
    val queue: Long? = null,
)

/** A page gives a file: its name, size and folder, then now or later. */
@Composable
internal fun SaveSheet(b: Browser, ask: AskSave, queues: List<QueueChoice>, onSaved: (Added) -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val asks = rememberPhoneAsks()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val f = ask.file
    var name by remember(ask) { mutableStateOf(f.name) }
    var typed by remember(ask) { mutableStateOf(false) }
    var size by remember(ask) { mutableStateOf(f.size) }
    var asking by remember(ask) { mutableStateOf(f.made == null && f.size < 0 && !f.posted) }
    var folder by remember(ask) { mutableStateOf<Pair<String, String>?>(null) }
    var queue by remember(ask) { mutableStateOf<Long?>(null) }
    var taken by remember(ask) { mutableStateOf<Pair<Sent.NameTaken, Boolean>?>(null) }
    var failed by remember(ask) { mutableStateOf(false) }
    var busy by remember(ask) { mutableStateOf(false) }
    val made = f.made?.state?.collectAsStateWithLifecycle()?.value
    val here = f.made?.size?.collectAsStateWithLifecycle()?.value ?: 0L
    val whole = f.made?.whole ?: -1L

    LaunchedEffect(ask) {
        if (!asking) return@LaunchedEffect
        b.look.look(f)?.takeIf { it.ok }?.let { l ->
            if (l.size > 0) size = l.size
            if (!typed) name = l.name ?: Types.typed(f.name, l.mime)
        }
        asking = false
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        folder = uri.toString() to (DocumentFile.fromTreeUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty())
    }

    fun save(now: Boolean, duplicates: Duplicates?) {
        if (busy) return
        busy = true
        failed = false
        val choice = SaveChoice(Naming.sanitize(name).ifBlank { f.name }, folder?.first, now, queue, duplicates)
        // The app's own scope: the sheet may be gone before a large file is in its folder.
        g.scope.launch {
            val done = try {
                g.saves.save(f, choice)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
            withContext(Dispatchers.Main) {
                busy = false
                when (done) {
                    null -> failed = true
                    is Added.NameTaken -> taken = Sent.NameTaken(done.name, done.folder) to now
                    else -> {
                        ask.taken()
                        b.dismiss(ask)
                        onSaved(done)
                    }
                }
            }
        }
    }

    val where = folder?.second ?: remember(settings, name) { folderLabel(g, name) }
    Sheet(onDismiss = { b.dismiss(ask) }) {
        SaveContent(
            SaveLook(
                name, if (f.made == null) size else whole, asking, Address.host(f.page), where, f.posted, made,
                part = if (whole > 0) (here.toFloat() / whole).coerceIn(0f, 1f) else null, busy = busy, failed = failed, taken = taken?.first, queues = queues, queue = queue,
            ),
            onName = {
                name = it
                typed = true
            },
            onFolder = { runCatching { picker.launch(folder?.first?.let(Uri::parse)) } },
            onQueue = { queue = it },
            onStart = { asks { save(true, null) } },
            onLater = { asks { save(false, null) } },
            onTaken = { how ->
                val now = taken?.second != false
                taken = null
                if (how == Duplicates.SKIP) b.dismiss(ask) else save(now, how)
            },
        )
    }
}

/** Where a file called [name] goes, as a person calls the place. */
private fun folderLabel(g: Graph, name: String): String {
    val s = g.settings.flow.value
    val f = g.storage.folder(s, name)
    val picked = (listOf(s.folderUri to s.folderLabel) + s.kindFolders.values.map { it.first to it.second }).firstOrNull { (uri, _) -> uri.isNotEmpty() && f.treeUri?.startsWith(uri) == true }
    return picked?.second ?: f.dir.let { d -> listOfNotNull(d.parentFile?.name, d.name).joinToString(File.separator) }
}

@Composable
fun SaveContent(
    look: SaveLook,
    onName: (String) -> Unit = {},
    onFolder: () -> Unit = {},
    onQueue: (Long?) -> Unit = {},
    onStart: () -> Unit = {},
    onLater: () -> Unit = {},
    onTaken: (Duplicates) -> Unit = {},
) {
    val c = Ddm.colors
    val fmt = rememberFormats()
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        KindIcon(look.name, size = 52.dp)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.browser_save_title), style = MaterialTheme.typography.titleLarge)
            Text(
                listOfNotNull(
                    when {
                        look.size > 0 -> fmt.size(look.size)
                        look.asking -> stringResource(R.string.browser_find_asking)
                        look.made == MadeFile.State.COMING -> null
                        else -> stringResource(R.string.browser_size_unknown)
                    },
                    look.from?.let { stringResource(R.string.browser_from, ltr(it)) },
                ).let { factLine(it) },
                style = MaterialTheme.typography.bodyMedium, color = c.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
    }
    if (look.taken != null) {
        NameTakenChoice(look.taken, onTaken)
        Spacer(Modifier.height(12.dp))
        return
    }
    NameField(look.name, onName)
    OneRow(
        title = stringResource(R.string.add_folder), summary = ltr(look.folder), summaryAccent = true, modifier = Modifier.testTag("browser-save-folder"),
        leading = { Icon(Icons.Rounded.Folder, contentDescription = null, tint = c.textSecondary) }, onClick = onFolder,
    )
    if (look.queues.isNotEmpty()) {
        // Each tap goes on to the next queue, and back to none.
        val at = look.queues.indexOfFirst { it.id == look.queue }
        OneRow(
            title = stringResource(R.string.browser_queue), summary = look.queues.getOrNull(at)?.name ?: stringResource(R.string.browser_queue_none), summaryAccent = true,
            leading = { Icon(Icons.Rounded.Queue, contentDescription = null, tint = c.textSecondary) },
            onClick = { onQueue(look.queues.getOrNull(at + 1)?.id) },
        )
    }
    if (look.posted) Note(Icons.Rounded.Info, stringResource(R.string.browser_save_posted), c.warn)
    when (look.made) {
        MadeFile.State.COMING -> Column(Modifier.padding(horizontal = 24.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.browser_save_coming), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            CometProgress(look.part, Flow.RUNNING, Modifier.fillMaxWidth())
        }
        MadeFile.State.BROKEN -> Note(Icons.Rounded.ErrorOutline, stringResource(R.string.browser_save_broken), c.bad)
        MadeFile.State.FULL -> Note(Icons.Rounded.ErrorOutline, stringResource(R.string.browser_save_full), c.bad)
        else -> Unit
    }
    if (look.failed && look.made != MadeFile.State.BROKEN && look.made != MadeFile.State.FULL) Note(Icons.Rounded.ErrorOutline, stringResource(R.string.browser_save_failed), c.bad)
    Spacer(Modifier.height(10.dp))
    // What is still with the page comes once the person says yes.
    val can = look.name.isNotBlank() && !look.busy && look.made != MadeFile.State.BROKEN && look.made != MadeFile.State.FULL
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        // A file that is here already has no later.
        if (look.made == null) SoftButton(stringResource(R.string.browser_later), Modifier.weight(1f).testTag("browser-save-later"), enabled = can, onClick = onLater)
        PillButton(stringResource(if (look.made == null) R.string.action_start else R.string.action_save), Modifier.weight(1f).testTag("browser-save-start"), enabled = can, onClick = onStart)
    }
    Spacer(Modifier.height(16.dp))
}

/** The file's name; touched, its first part is picked, so typing keeps its ending. */
@Composable
private fun NameField(name: String, onName: (String) -> Unit) {
    val c = Ddm.colors
    var field by remember { mutableStateOf(TextFieldValue(name, TextRange(0, name.substringBeforeLast('.', name).length))) }
    // The server's own name came in meanwhile.
    if (field.text != name) field = TextFieldValue(name, TextRange(0, name.substringBeforeLast('.', name).length))
    OutlinedTextField(
        value = field,
        onValueChange = {
            field = it
            if (it.text != name) onName(it.text)
        },
        modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp).testTag("browser-save-name"),
        label = { Text(stringResource(R.string.browser_name)) }, maxLines = 3, shape = MaterialTheme.shapes.medium,
        colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = c.accent, unfocusedBorderColor = c.divider, cursorColor = c.accent, focusedLabelColor = c.accent),
    )
}

/** Several finds at once, with no more questions: each keeps its name (numbered when it is taken) and its usual folder. */
internal suspend fun saveAll(g: Graph, files: List<PendingFile>): Int {
    var n = 0
    for (f in files) {
        val how = if (g.settings.flow.value.duplicates == Duplicates.ASK) Duplicates.RENAME else null
        val added = try {
            g.saves.save(f, SaveChoice(f.name, duplicates = how))
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }
        if (added is Added.New || added is Added.Existing) n++
    }
    return n
}
