package ke.co.kavangi.dannex.ui.browser

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.FileDownload
import androidx.compose.material.icons.rounded.FileUpload
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.BookmarkDao
import ke.co.kavangi.dannex.browser.BookmarkEntity
import ke.co.kavangi.dannex.browser.BookmarkHtml
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.Meant
import ke.co.kavangi.dannex.browser.SearchEngine
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.core.readAtMost
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Where a page of these lists goes when it is opened. */
enum class Into { HERE, TAB, PRIVATE }

@Composable
internal fun BookmarksPage(b: Browser, onOpen: (String, Into) -> Unit, onClose: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snacks = rememberSnackState()
    val dao = b.db.bookmarks()
    val all by remember(b) { dao.observe() }.collectAsStateWithLifecycle(null)
    var folder by rememberSaveable { mutableLongStateOf(0L) }
    var held by remember { mutableStateOf<BookmarkEntity?>(null) }
    var editing by remember { mutableStateOf<BookmarkEntity?>(null) }
    var moving by remember { mutableStateOf<BookmarkEntity?>(null) }
    var more by remember { mutableStateOf(false) }
    val list = all.orEmpty()
    val here = list.firstOrNull { it.id == folder }
    fun up() {
        if (folder == 0L) onClose() else folder = here?.parent ?: 0L
    }
    BackHandler(onBack = ::up)

    val title = stringResource(R.string.browser_bookmarks)
    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch { snacks.show(takeIn(context, b, uri)) }
    }
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/html")) { uri ->
        if (uri != null) scope.launch { snacks.show(giveOut(context, b, uri, title)) }
    }
    val removed = stringResource(R.string.browser_bookmark_removed)
    val undo = stringResource(R.string.action_undo)

    OverPage {
        BookmarksContent(
            title = here?.title ?: title, items = list.filter { it.parent == folder }, sizes = { f -> list.count { it.parent == f } }, read = all != null,
            icon = { b.iconOf(it) }, onBack = ::up, onNewFolder = { editing = BookmarkEntity(parent = folder, title = "") }, onMore = { more = true },
            onPick = { m -> if (m.url == null) folder = m.id else onOpen(m.url, Into.HERE) }, onHold = { held = it },
        )
        SnackHost(snacks, Modifier.align(Alignment.BottomCenter))
    }
    held?.let { m ->
        Sheet({ held = null }) {
            SheetTitle(m.title, m.url)
            val url = m.url
            fun then(f: () -> Unit): () -> Unit = {
                held = null
                f()
            }
            if (url != null) {
                Deed(Icons.Rounded.Tab, R.string.browser_open_tab, onClick = then { onOpen(url, Into.TAB) })
                Deed(Icons.Rounded.VisibilityOff, R.string.browser_open_private, onClick = then { onOpen(url, Into.PRIVATE) })
            }
            Deed(Icons.Rounded.Edit, R.string.browser_edit, onClick = then { editing = m })
            if (list.any { it.isFolder && it.id != m.id } || m.parent != 0L) Deed(Icons.AutoMirrored.Rounded.KeyboardArrowRight, R.string.browser_move, onClick = then { moving = m })
            Deed(Icons.Rounded.Delete, R.string.action_remove, tint = Ddm.colors.bad, onClick = then {
                scope.launch {
                    val gone = dao.remove(m.id)
                    snacks.show(removed, undo) { scope.launch { dao.putAll(gone) } }
                }
            })
        }
    }
    editing?.let { m ->
        BookmarkDialog(m, b.settings.flow.collectAsState().value.engine, onDismiss = { editing = null }) { next ->
            editing = null
            scope.launch {
                if (next.id == 0L) dao.insert(next.copy(position = dao.nextPlace(next.parent), addedAt = System.currentTimeMillis())) else dao.put(next)
            }
        }
    }
    moving?.let { m ->
        // Not into itself, nor into a folder inside it.
        val not = remember(m, list) { BookmarkDao.inside(list, m.id).map { it.id }.toSet() }
        Sheet({ moving = null }) {
            SheetTitle(stringResource(R.string.browser_move_to), null)
            val places = listOf<BookmarkEntity?>(null) + list.filter { it.isFolder && it.id !in not }
            for (p in places) {
                val id = p?.id ?: 0L
                OneRow(
                    p?.title ?: title, leading = { FolderIcon() }, trailing = if (id == m.parent) ({ Icon(Icons.Rounded.Check, contentDescription = null, tint = Ddm.colors.accent) }) else null,
                    onClick = {
                        moving = null
                        if (id != m.parent) scope.launch { dao.put(m.copy(parent = id, position = dao.nextPlace(id))) }
                    },
                )
            }
        }
    }
    if (more) {
        Sheet({ more = false }) {
            Deed(Icons.Rounded.FileDownload, R.string.browser_import, R.string.browser_import_text) {
                more = false
                runCatching { importer.launch(arrayOf("text/html", "application/octet-stream", "text/plain")) }
            }
            Deed(Icons.Rounded.FileUpload, R.string.browser_export, R.string.browser_export_text, enabled = list.isNotEmpty()) {
                more = false
                runCatching { exporter.launch("bookmarks.html") }
            }
        }
    }
}

@Composable
fun BookmarksContent(
    title: String,
    items: List<BookmarkEntity>,
    sizes: (Long) -> Int,
    read: Boolean,
    icon: @Composable (String?) -> Bitmap?,
    onBack: () -> Unit = {},
    onNewFolder: () -> Unit = {},
    onMore: () -> Unit = {},
    onPick: (BookmarkEntity) -> Unit = {},
    onHold: (BookmarkEntity) -> Unit = {},
) {
    val c = Ddm.colors
    LargeTitleScreen(
        title = title, navigation = { BackButton(onBack) }, bottomSpace = 24.dp,
        actions = {
            ActionIcon(Icons.Rounded.CreateNewFolder, stringResource(R.string.browser_new_folder), tint = c.text, onClick = onNewFolder)
            ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more), tint = c.text, onClick = onMore)
        },
    ) {
        if (read && items.isEmpty()) {
            item(key = "empty") {
                EmptyState(stringResource(R.string.browser_no_bookmarks), stringResource(R.string.browser_no_bookmarks_text), scene = Scene.SEARCH)
            }
        }
        itemsIndexed(items, key = { _, m -> m.id }, contentType = { _, m -> m.isFolder }) { i, m ->
            val host = Address.host(m.url)
            CardSegment(i, items.size, Modifier.testTag("browser-bookmark")) {
                if (i > 0) Divider()
                OneRow(
                    title = m.title.ifBlank { host.orEmpty() },
                    summary = if (m.isFolder) sizes(m.id).let { pluralStringResource(R.plurals.browser_in_folder, it, numeral(it)) } else ltr(m.url.orEmpty().substringAfter("://").trimEnd('/').take(120)),
                    leading = { if (m.isFolder) FolderIcon() else SiteIcon(host.orEmpty(), icon(host)) },
                    trailing = { ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more), tint = c.textSecondary) { onHold(m) } },
                    titleMaxLines = 1, onLongClick = { onHold(m) }, onClick = { onPick(m) },
                )
            }
        }
    }
}

/** What a sheet is about, over its choices. */
@Composable
internal fun SheetTitle(title: String, url: String?) {
    Text(title, style = MaterialTheme.typography.titleLarge, maxLines = 3, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 24.dp))
    if (url != null) {
        Text(
            ltr(url.take(300)), style = MaterialTheme.typography.bodySmall, maxLines = 3, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 2.dp),
        )
    }
    Spacer(Modifier.height(8.dp))
}

/** One thing that can be done, in a sheet. */
@Composable
internal fun Deed(icon: ImageVector, text: Int, summary: Int? = null, tint: Color = Ddm.colors.textSecondary, enabled: Boolean = true, onClick: () -> Unit) = OneRow(
    stringResource(text), summary = summary?.let { stringResource(it) }, enabled = enabled,
    leading = { Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(24.dp)) }, onClick = onClick,
)

/** A bookmark's (or a folder's, without an address) name and address. */
@Composable
internal fun BookmarkDialog(m: BookmarkEntity, engine: SearchEngine, onDismiss: () -> Unit, onSave: (BookmarkEntity) -> Unit) {
    val c = Ddm.colors
    var title by rememberSaveable(m.id) { mutableStateOf(m.title) }
    var url by rememberSaveable(m.id) { mutableStateOf(m.url.orEmpty()) }
    val address = if (m.isFolder) null else (Address.meant(url, engine) as? Meant.Page)?.url
    val good = if (m.isFolder) title.isNotBlank() else address != null
    val colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = c.accent, cursorColor = c.accent, focusedLabelColor = c.accent)
    OneDialog(
        onDismiss = onDismiss,
        title = stringResource(if (m.isFolder && m.id == 0L) R.string.browser_new_folder else R.string.browser_edit),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss),
            DialogButton(stringResource(R.string.action_save)) { if (good) onSave(m.copy(title = title.trim().take(500), url = address)) },
        ),
    ) {
        OutlinedTextField(title, { title = it }, Modifier.fillMaxWidth().padding(top = 4.dp), label = { Text(stringResource(R.string.browser_name)) }, singleLine = true, colors = colors)
        if (!m.isFolder) {
            OutlinedTextField(
                url, { url = it }, Modifier.fillMaxWidth().padding(top = 8.dp), label = { Text(stringResource(R.string.browser_address)) }, singleLine = true, isError = !good,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri), colors = colors,
            )
        }
    }
}

// ---- files ----------------------------------------------------------------------------------------

private suspend fun takeIn(context: Context, b: Browser, uri: Uri): String {
    val made = withContext(Dispatchers.IO) {
        runCatching {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readAtMost(BookmarkHtml.MAX_FILE) } ?: return@runCatching 0
            if (bytes.size > BookmarkHtml.MAX_FILE) return@runCatching 0
            val items = BookmarkHtml.read(bytes.decodeToString())
            if (items.isEmpty()) 0 else b.db.bookmarks().add(items, 0)
        }.getOrDefault(0)
    }
    return if (made == 0) context.getString(R.string.browser_import_none) else context.resources.getQuantityString(R.plurals.browser_imported, made, Formats(context).count(made.toLong()))
}

private suspend fun giveOut(context: Context, b: Browser, uri: Uri, title: String): String {
    val made = withContext(Dispatchers.IO) {
        runCatching {
            val items = BookmarkDao.tree(b.db.bookmarks().all())
            context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(BookmarkHtml.write(items, title).toByteArray()) } ?: return@runCatching -1
            items.sumOf { it.count() }
        }.getOrDefault(-1)
    }
    return if (made < 0) context.getString(R.string.browser_export_failed) else context.resources.getQuantityString(R.plurals.browser_exported, made, Formats(context).count(made.toLong()))
}
