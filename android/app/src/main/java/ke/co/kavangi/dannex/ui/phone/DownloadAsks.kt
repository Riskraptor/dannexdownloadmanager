package ke.co.kavangi.dannex.ui.phone

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Checksums
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.downloads.NotRenamed
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.SnackState
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.settings.Choice
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.VideoSheet
import ke.co.kavangi.dannex.video.PageRef

/**
 * What can be asked about a download before it is done (its new name, its folder, its queue, an
 * address that works again, the videos on its page, its checksum, whether its file goes too): the same from the list,
 * the sheet and the download's own page. One question at a time, drawn by [rememberDownloadAsks].
 */
@Stable
class DownloadAsks internal constructor(private val pickFolder: (DownloadEntity) -> Unit, private val vm: PhoneViewModel) {
    internal sealed interface Ask {
        data class Name(val d: DownloadEntity) : Ask
        data class Queue(val items: List<DownloadEntity>) : Ask
        data class Address(val d: DownloadEntity) : Ask
        data class Look(val d: DownloadEntity) : Ask
        data class Sums(val d: DownloadEntity) : Ask
        data class Remove(val entries: List<Entry>) : Ask
    }

    internal var ask by mutableStateOf<Ask?>(null)

    fun rename(d: DownloadEntity) { ask = Ask.Name(d) }
    fun queue(items: List<DownloadEntity>) { if (items.isNotEmpty()) ask = Ask.Queue(items) }
    fun address(d: DownloadEntity) { ask = Ask.Address(d) }
    fun look(d: DownloadEntity) { ask = Ask.Look(d) }
    fun checksum(d: DownloadEntity) { ask = Ask.Sums(d) }
    fun move(d: DownloadEntity) = pickFolder(d)

    /**
     * [entries] off the list. Asked first only when there is a choice to make (a file that could
     * go with its row); otherwise they go at once, with Undo.
     */
    fun remove(entries: List<Entry>) {
        if (entries.isEmpty()) return
        val choice = entries.any { it.finished || (it is Entry.Torrent && it.t.done > 0) }
        if (choice) ask = Ask.Remove(entries) else vm.remove(entries, deleteFile = false)
    }
}

/** The questions and their dialogs; what came of moving a file is said on [snacks]. */
@Composable
fun rememberDownloadAsks(vm: PhoneViewModel, snacks: SnackState, queues: List<QueueEntity>, onRemoved: () -> Unit = {}): DownloadAsks {
    val context = LocalContext.current
    val res = LocalResources.current
    val haptics = LocalHapticFeedback.current
    var moving by rememberSaveable { mutableLongStateOf(0L) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        val id = moving
        moving = 0
        if (uri == null || id == 0L) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        vm.moveTo(id, uri.toString()) { why ->
            haptics.performHapticFeedback(if (why == null) HapticFeedbackType.Confirm else HapticFeedbackType.Reject)
            snacks.show(res.getString(if (why == null) R.string.move_done else notMovedText(why)))
        }
    }
    val asks = remember(vm) {
        DownloadAsks({ d ->
            moving = d.id
            runCatching { pick.launch(null) }
        }, vm)
    }
    val dismiss = { asks.ask = null }
    when (val a = asks.ask) {
        null -> Unit
        is DownloadAsks.Ask.Name -> RenameDialog(a.d, vm, dismiss)
        is DownloadAsks.Ask.Queue -> QueueChoice(a.items.map { it.queueId }, queues, dismiss) { vm.toQueue(a.items.map { it.id }, it) }
        is DownloadAsks.Ask.Address -> AddressDialog(a.d, dismiss) { vm.renewAddress(a.d, it) }
        is DownloadAsks.Ask.Look -> VideoSheet(PageRef(a.d.url, referer = a.d.referer, userAgent = a.d.userAgent), onDismiss = dismiss)
        is DownloadAsks.Ask.Sums -> ChecksumDialog(a.d, vm, dismiss)
        is DownloadAsks.Ask.Remove -> RemoveDialog(a.entries, dismiss) { alsoFile ->
            vm.remove(a.entries, alsoFile)
            onRemoved()
        }
    }
    return asks
}

/** Why a file stayed where it was. */
fun notMovedText(why: Storage.NotMoved): Int = when (why) {
    Storage.NotMoved.NO_ROOM -> R.string.move_no_room
    Storage.NotMoved.TOO_BIG -> R.string.move_too_big
    Storage.NotMoved.UNREACHABLE -> R.string.move_unreachable
    Storage.NotMoved.FAILED -> R.string.move_failed
}

/** Which queue downloads now in [now] go to; picking one closes it. */
@Composable
fun QueueChoice(now: List<Long?>, queues: List<QueueEntity>, onDismiss: () -> Unit, onPick: (Long) -> Unit) {
    val context = LocalContext.current
    val options = queues.map { it.id to it.label(context) } + (Queues.NONE to stringResource(R.string.queue_none))
    // Several from different queues: none is the chosen one.
    val selected = now.map { it ?: Queues.NONE }.distinct().singleOrNull() ?: -1L
    Choice(stringResource(R.string.queue_choose), options, selected, onDismiss, note = stringResource(R.string.queue_choose_note), onPick = onPick)
}

/**
 * The queue new downloads wait in ([queue]), as a row that changes it: its name and what it waits
 * for now (its hours, a stop). Add a download and the video sheet show it alike.
 */
@Composable
fun QueueRow(queues: List<QueueEntity>, queue: Long, standing: (QueueEntity) -> Standing, onPick: (Long) -> Unit) {
    val context = LocalContext.current
    val fmt = rememberFormats()
    var choosing by rememberSaveable { mutableStateOf(false) }
    NavRow(
        stringResource(R.string.info_queue),
        queues.firstOrNull { it.id == queue }?.let { q ->
            listOfNotNull(q.label(context), standing(q).takeIf { it !is Standing.Open }?.words(context, fmt, q.timed)).joinToString(" · ")
        } ?: stringResource(R.string.queue_none),
    ) { choosing = true }
    if (choosing) QueueChoice(listOf(queue), queues, { choosing = false }, onPick)
}

@Composable
private fun fieldColors() = OutlinedTextFieldDefaults.colors(
    focusedBorderColor = Ddm.colors.accent, unfocusedBorderColor = Ddm.colors.divider, cursorColor = Ddm.colors.accent, focusedLabelColor = Ddm.colors.accent,
)

@Composable
private fun RenameDialog(d: DownloadEntity, vm: PhoneViewModel, dismiss: () -> Unit) {
    // The name chosen, its ending left out of it: what the person types takes the name's place.
    val stem = d.fileName.substringBeforeLast('.', d.fileName).length
    var text by remember(d.id) { mutableStateOf(TextFieldValue(d.fileName, TextRange(0, stem))) }
    var why by remember(d.id) { mutableStateOf<NotRenamed?>(null) }
    var busy by remember(d.id) { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    fun go() {
        if (busy || text.text.isBlank()) return
        if (text.text.trim() == d.fileName) return dismiss()
        busy = true
        vm.rename(d, text.text) {
            busy = false
            why = it
            if (it == null) dismiss()
        }
    }
    OneDialog(
        onDismiss = dismiss,
        title = stringResource(R.string.rename_file_title),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.action_rename)) { go() },
        ),
    ) {
        OutlinedTextField(
            value = text,
            onValueChange = {
                text = it
                why = null
            },
            isError = why != null,
            supportingText = { why?.let { Text(stringResource(if (it == NotRenamed.TAKEN) R.string.rename_taken else R.string.rename_failed)) } },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { go() }),
            maxLines = 3,
            shape = MaterialTheme.shapes.medium,
            colors = fieldColors(),
            modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("rename-field"),
        )
    }
}

/** An address that expired: a new one for the same file, from the clipboard when there is one. */
@Composable
private fun AddressDialog(d: DownloadEntity, dismiss: () -> Unit, onRenew: (String) -> Unit) {
    val context = LocalContext.current
    var text by remember(d.id) { mutableStateOf(clipboardAddress(context)?.takeIf { it != d.url } ?: "") }
    val usable = Links.isHttp(text)
    OneDialog(
        onDismiss = dismiss,
        title = stringResource(R.string.renew_title),
        text = stringResource(R.string.renew_text),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(R.string.renew_go)) {
                if (usable) {
                    onRenew(text.trim())
                    dismiss()
                }
            },
        ),
    ) {
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            label = { Text(stringResource(R.string.add_link_label)) },
            isError = text.isNotBlank() && !usable,
            supportingText = { if (text.isNotBlank() && !usable) Text(stringResource(R.string.renew_not_link)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            maxLines = 4,
            shape = MaterialTheme.shapes.medium,
            colors = fieldColors(),
            modifier = Modifier.fillMaxWidth().padding(top = 12.dp).testTag("renew-field"),
        )
    }
}

private fun clipboardAddress(context: Context): String? {
    val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
    val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString() ?: return null
    return Links.pick(null, text, null)?.takeIf(Links::isHttp)
}

/** A finished file's checksums, each to copy; one pasted from a site is compared with them. */
@Composable
private fun ChecksumDialog(d: DownloadEntity, vm: PhoneViewModel, dismiss: () -> Unit) {
    val context = LocalContext.current
    var read by remember(d.id) { mutableLongStateOf(0L) }
    var sums by remember(d.id) { mutableStateOf<Checksums?>(null) }
    var gone by remember(d.id) { mutableStateOf(false) }
    LaunchedEffect(d.id) {
        sums = vm.checksums(d) { read = it }
        gone = sums == null
    }
    OneDialog(
        onDismiss = dismiss,
        title = stringResource(R.string.checksum_title),
        text = if (gone) stringResource(R.string.checksum_gone) else null,
        buttons = listOf(DialogButton(stringResource(R.string.action_close), onClick = dismiss)),
    ) {
        val s = sums
        if (s != null) {
            ChecksumLines(s) { copyText(context, it) }
        } else if (!gone) {
            Text(stringResource(R.string.checksum_reading), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary)
            Spacer(Modifier.height(12.dp))
            Progress(if (d.size > 0) read.toFloat() / d.size else null)
            Spacer(Modifier.height(8.dp))
        }
    }
}

@Composable
internal fun ChecksumLines(s: Checksums, given: String = "", onCopy: (String) -> Unit) {
    val c = Ddm.colors
    var theirs by remember(s) { mutableStateOf(given) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val match = s.matches(theirs)
        val wrong = match == null && Checksums.looksRight(theirs)
        OutlinedTextField(
            value = theirs,
            onValueChange = { theirs = it },
            label = { Text(stringResource(R.string.checksum_compare)) },
            isError = wrong,
            supportingText = {
                when {
                    match != null -> Text(stringResource(R.string.checksum_same, match), color = c.good)
                    wrong -> Text(stringResource(R.string.checksum_differs))
                    else -> Text(stringResource(R.string.checksum_compare_hint))
                }
            },
            textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace, color = c.text),
            maxLines = 3,
            shape = MaterialTheme.shapes.medium,
            colors = fieldColors(),
            modifier = Modifier.fillMaxWidth().testTag("checksum-field"),
        )
        listOf("SHA-256" to s.sha256, "SHA-1" to s.sha1, "MD5" to s.md5).forEach { (name, value) ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(name, style = MaterialTheme.typography.labelMedium, color = if (match == name) c.good else c.textSecondary)
                    Text(ltr(value), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = c.text)
                }
                ActionIcon(Icons.Rounded.ContentCopy, stringResource(R.string.checksum_copy, name), tint = c.accent) { onCopy(value) }
            }
        }
    }
}

/** [entries] off the list: their finished files stay unless the person says they go too. */
@Composable
private fun RemoveDialog(entries: List<Entry>, dismiss: () -> Unit, onRemove: (Boolean) -> Unit) {
    var alsoFile by remember(entries) { mutableStateOf(false) }
    OneDialog(
        onDismiss = dismiss,
        title = if (entries.size == 1) stringResource(R.string.remove_one_title, entries.first().title)
        else pluralStringResource(R.plurals.remove_many_title, entries.size, entries.size),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = dismiss),
            DialogButton(stringResource(if (alsoFile) R.string.action_delete else R.string.action_remove), destructive = alsoFile) {
                dismiss()
                onRemove(alsoFile)
            },
        ),
    ) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Checkbox) { alsoFile = !alsoFile }.padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(
                checked = alsoFile,
                onCheckedChange = { alsoFile = it },
                colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
            )
            Text(stringResource(R.string.delete_file_too), style = MaterialTheme.typography.bodyLarge)
        }
    }
}
