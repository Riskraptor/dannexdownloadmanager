package ke.co.kavangi.dannex.ui.phone

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.downloads.Look
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.rememberPhoneAsks
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.VideoSheet
import ke.co.kavangi.dannex.video.PageRef
import kotlinx.coroutines.delay

/** One of the addresses found in what was pasted. */
data class Found(val url: String, val look: Look, val ticked: Boolean)

/** How long the typing rests before the addresses in it are looked at. */
private const val TYPING_MS = 450L

/**
 * Many downloads at once: links pasted in any text, each found, named and sized by its server
 * (a video's page by the phone, which looks at it), ticked or not, then all added together to
 * one queue and folder. A playlist or a channel is opened on its own sheet instead.
 */
@Composable
fun AddSeveral(onBack: () -> Unit) {
    val g = rememberGraph()
    val vm: PhoneViewModel = viewModel { PhoneViewModel(g) }
    val fmt = rememberFormats()
    val context = LocalContext.current
    val asks = rememberPhoneAsks()
    val queues by g.queues.list.collectAsStateWithLifecycle()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val looks by vm.looks.collectAsStateWithLifecycle()
    var text by rememberSaveable { mutableStateOf("") }
    // The addresses as they were when the typing last rested: nothing is asked of a server for
    // half an address.
    var urls by remember { mutableStateOf(Links.all(text)) }
    var left by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var queue by rememberSaveable { mutableLongStateOf(settings.newQueue.toLong()) }
    var folder by rememberSaveable { mutableStateOf<String?>(null) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    // A playlist or a channel, opened to choose from it.
    var opened by remember { mutableStateOf<String?>(null) }

    // Several links on the clipboard are what the person came for (unless Settings says not to look).
    LaunchedEffect(Unit) {
        if (text.isEmpty() && settings.clipboardCatch) clip(context).takeIf { Links.all(it).size > 1 }?.let { text = it }
    }
    LaunchedEffect(text) {
        if (urls.isNotEmpty() || text.length < 8) delay(TYPING_MS)
        urls = Links.all(text)
        vm.look(urls)
    }
    // The network back while this is open: pages it kept from being looked at are looked at again.
    val online by g.network.state.collectAsStateWithLifecycle()
    LaunchedEffect(online.connected) {
        if (online.connected) vm.lookAgain(vm.looks.value.filterValues { it.again }.keys)
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        folder = uri.toString()
    }
    val found = urls.map { u ->
        val look = looks[u] ?: vm.firstLook(u)
        Found(u, look, ticked = look.usable && u !in left)
    }
    AddSeveralPage(
        text = text,
        onText = { text = it },
        onPaste = { clip(context).trim().takeIf { it.isNotEmpty() }?.let { text = if (text.isBlank()) it else text.trimEnd() + "\n" + it } },
        found = found,
        fmt = fmt,
        onTick = { f -> left = if (f.ticked) left + f.url else left - f.url },
        queue = queues.firstOrNull { it.id == queue }?.label(context) ?: stringResource(R.string.queue_none),
        onQueue = { choosing = true },
        folder = folder?.let { remember(it) { DocumentFile.fromTreeUri(context, android.net.Uri.parse(it))?.name } } ?: stringResource(R.string.folder_use_default),
        onFolder = { runCatching { pickFolder.launch(null) } },
        busy = busy,
        onBack = onBack,
        onOpen = { opened = it.url },
        onAgain = { vm.lookAgain(listOf(it.url)) },
    ) {
        asks {
            busy = true
            vm.addSeveral(context, found.filter { it.ticked }.map { it.url }, queue, folder) { onBack() }
        }
    }
    if (choosing) QueueChoice(listOf(queue), queues, { choosing = false }) { queue = it }
    opened?.let { VideoSheet(PageRef(it), folderUri = folder, queue = queue) { opened = null } }
}

private fun clip(context: Context): String =
    context.getSystemService(ClipboardManager::class.java)?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()

/** The page itself, given what it shows. */
@Composable
internal fun AddSeveralPage(
    text: String,
    onText: (String) -> Unit,
    onPaste: () -> Unit,
    found: List<Found>,
    fmt: Formats,
    onTick: (Found) -> Unit,
    queue: String,
    onQueue: () -> Unit,
    folder: String,
    onFolder: () -> Unit,
    busy: Boolean,
    onBack: () -> Unit,
    /** A list's row tapped: its own sheet. */
    onOpen: (Found) -> Unit = {},
    /** A row whose look failed for a while only, tapped: looked at again. */
    onAgain: (Found) -> Unit = {},
    onAdd: () -> Unit,
) {
    val c = Ddm.colors
    val chosen = found.filter { it.ticked }
    val size = chosen.sumOf { it.look.size.coerceAtLeast(0) }
    Box(Modifier.fillMaxSize().background(c.page).imePadding()) {
        LargeTitleScreen(
            title = stringResource(R.string.add_several_title),
            navigation = { BackButton(onBack) },
            actions = { ActionIcon(Icons.Rounded.ContentPaste, stringResource(R.string.action_paste), onClick = onPaste) },
            bottomSpace = 84.dp,
        ) {
            item(key = "field") {
                OutlinedTextField(
                    value = text,
                    onValueChange = onText,
                    label = { Text(stringResource(R.string.add_several_label)) },
                    placeholder = { Text(stringResource(R.string.add_several_hint)) },
                    minLines = 4,
                    maxLines = 8,
                    // Addresses, read left to right in every language.
                    textStyle = androidx.compose.material3.LocalTextStyle.current.copy(textDirection = androidx.compose.ui.text.style.TextDirection.Ltr),
                    shape = MaterialTheme.shapes.large,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = c.accent, unfocusedBorderColor = c.divider, cursorColor = c.accent, focusedLabelColor = c.accent,
                        focusedContainerColor = c.card, unfocusedContainerColor = c.card,
                    ),
                    modifier = Readable.padding(horizontal = 16.dp, vertical = 6.dp).testTag("several-field"),
                )
            }
            if (found.isNotEmpty()) {
                item(key = "count") {
                    val words = pluralStringResource(R.plurals.links_found, found.size, found.size)
                    SectionHeader(if (size > 0) words + " · " + fmt.size(size) else words)
                }
                itemsIndexed(found, key = { _, f -> f.url }, contentType = { _, _ -> "found" }) { i, f ->
                    CardSegment(i, found.size, Modifier.animateItem()) { FoundRow(f, fmt, onOpen = { onOpen(f) }, onAgain = { onAgain(f) }) { onTick(f) } }
                }
                item(key = "where") {
                    Column(Modifier.padding(top = 14.dp)) {
                        Card {
                            NavRow(stringResource(R.string.info_queue), queue, onClick = onQueue)
                            Divider()
                            NavRow(stringResource(R.string.add_folder), folder, onClick = onFolder)
                        }
                    }
                }
            }
        }
        // The one thing to do, always in reach above the keyboard.
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(c.page).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 12.dp), contentAlignment = Alignment.Center) {
            PillButton(
                if (busy) stringResource(R.string.adding) else if (chosen.isEmpty()) stringResource(R.string.action_download) else pluralStringResource(R.plurals.action_download_count, chosen.size, chosen.size),
                Readable.testTag("several-go"), enabled = chosen.isNotEmpty() && !busy, icon = Icons.Rounded.Download, onClick = onAdd,
            )
        }
    }
}

/** An address found: its file's type, name and size, and whether it is taken; a list's, a way into it. */
@Composable
private fun FoundRow(f: Found, fmt: Formats, onOpen: () -> Unit, onAgain: () -> Unit, onTick: () -> Unit) {
    val c = Ddm.colors
    val list = f.look.state == Look.State.LIST
    // A page that couldn't be looked at for a while only: a tap looks again.
    val again = f.look.state == Look.State.BAD && f.look.again
    // A list isn't one that can't be had: it is chosen from on its own sheet.
    val bad = !f.look.usable && !list
    val video = list || f.look.state == Look.State.VIDEO || f.look.live
    val line = when (f.look.state) {
        Look.State.LOOKING -> stringResource(R.string.look_looking)
        Look.State.MAGNET -> stringResource(R.string.look_magnet)
        Look.State.PAGE -> stringResource(R.string.look_page)
        Look.State.BAD -> stringResource(
            when (f.look.problem) {
                Problem.GONE -> R.string.look_gone
                Problem.DENIED -> R.string.look_denied
                null -> R.string.look_unknown
                // A video's page the phone looked at.
                Problem.SIGN_IN -> R.string.problem_sign_in
                Problem.PROTECTED -> R.string.problem_protected
                Problem.NO_VIDEO -> R.string.look_no_video
                Problem.NO_JOIN -> R.string.look_no_join
                Problem.SITE_BUSY -> R.string.problem_site_busy
                Problem.NETWORK -> R.string.look_no_answer
                else -> R.string.problem_server
            },
        ).let { if (again) it + " · " + stringResource(R.string.look_again) else it }
        Look.State.VIDEO -> listOfNotNull(
            if (f.look.count > 1) pluralStringResource(R.plurals.video_count, f.look.count, fmt.count(f.look.count.toLong())) else stringResource(R.string.look_video),
            if (f.look.live) stringResource(R.string.look_live) else null,
            f.look.size.takeIf { it >= 0 }?.let { fmt.size(it) },
        ).joinToString(" · ")
        Look.State.LIST -> listOfNotNull(
            stringResource(R.string.look_list),
            if (f.look.count > 0) pluralStringResource(R.plurals.video_count, f.look.count, fmt.count(f.look.count.toLong())) else null,
            stringResource(R.string.look_list_open),
        ).joinToString(" · ")
        Look.State.READY -> when {
            f.look.problem != null -> stringResource(R.string.look_no_answer)
            f.look.size >= 0 -> fmt.size(f.look.size)
            else -> stringResource(R.string.look_no_size)
        }
    }
    Row(
        Modifier.fillMaxWidth()
            .then(
                when {
                    list -> Modifier.clickable(role = Role.Button, onClick = onOpen)
                    again -> Modifier.clickable(role = Role.Button, onClick = onAgain)
                    else -> Modifier.toggleable(value = f.ticked, enabled = !bad, role = Role.Checkbox) { onTick() }
                },
            )
            .heightIn(min = 64.dp).padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // A video's title has no ending to tell its kind by.
        KindIcon(if (video) "video.mp4" else f.look.name, torrent = f.look.state == Look.State.MAGNET, size = 40.dp)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(f.look.name, style = MaterialTheme.typography.titleSmall, color = if (bad) c.textSecondary else c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(
                listOf(line, hostOf(f.url).let { if (it.isEmpty()) it else ke.co.kavangi.dannex.ui.ltr(it) }).filter { it.isNotEmpty() }.joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = if (bad) c.bad else c.textSecondary,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
        if (list) {
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = c.textSecondary, modifier = Modifier.padding(12.dp))
        } else if (again) {
            Icon(Icons.Rounded.Replay, contentDescription = null, tint = c.textSecondary, modifier = Modifier.padding(12.dp))
        } else {
            Checkbox(
                checked = f.ticked, onCheckedChange = null, enabled = !bad, modifier = Modifier.padding(12.dp),
                colors = CheckboxDefaults.colors(checkedColor = c.accent, checkmarkColor = c.onAccent),
            )
        }
    }
}

/** The site [url] is on, as a person says it; nothing for a magnet link. */
internal fun hostOf(url: String): String = url.substringAfter("://", "").substringBefore('/').substringBefore('?').substringAfterLast('@').substringBefore(':').removePrefix("www.")
