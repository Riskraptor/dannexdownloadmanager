package ke.co.kavangi.dannex.ui.browser

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.PhotoLibrary
import androidx.compose.material.icons.rounded.SelectAll
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.AskFiles
import ke.co.kavangi.dannex.browser.AskLeave
import ke.co.kavangi.dannex.browser.AskMagnet
import ke.co.kavangi.dannex.browser.AskPage
import ke.co.kavangi.dannex.browser.AskSignIn
import ke.co.kavangi.dannex.browser.AskUse
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.Held
import ke.co.kavangi.dannex.browser.Use
import ke.co.kavangi.dannex.browser.missing
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.DdmSwitch
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.DialogCard
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.theme.Ddm

// ---- what a site may use --------------------------------------------------------------------------

/** A site wants the place, the camera or the microphone: Dannex's own question, then (once) Android's. */
@Composable
internal fun UseDialog(b: Browser, ask: AskUse) {
    var keep by remember(ask) { mutableStateOf(!(ask.tab?.isPrivate ?: false)) }
    // Android's own answer decides: without it the site can't be given anything.
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        val all = b.missing(ask.uses).isEmpty()
        ask.reply(all, keep && all)
        b.dismiss(ask)
    }
    OneDialog(
        onDismiss = { b.dismiss(ask) }, title = useTitle(ask.origin, ask.uses), text = useText(ask.uses),
        buttons = listOf(
            DialogButton(stringResource(R.string.browser_use_never)) {
                ask.reply(false, keep)
                b.dismiss(ask)
            },
            DialogButton(stringResource(R.string.action_allow)) {
                val wanted = b.missing(ask.uses)
                if (wanted.isEmpty()) {
                    ask.reply(true, keep)
                    b.dismiss(ask)
                } else {
                    runCatching { launcher.launch(wanted.toTypedArray()) }.onFailure { b.dismiss(ask) }
                }
            },
        ),
    ) { Choice(stringResource(R.string.browser_use_remember), keep) { keep = it } }
}

/** The same question as it stands, for the pictures. */
@Composable
fun UseCard(origin: String, uses: Set<Use>) = DialogCard(
    useTitle(origin, uses), useText(uses),
    listOf(DialogButton(stringResource(R.string.browser_use_never)) {}, DialogButton(stringResource(R.string.action_allow)) {}),
) { Choice(stringResource(R.string.browser_use_remember), true) {} }

/** A switch within a question, in line with its words (a list's row stands further in). */
@Composable
private fun Choice(text: String, on: Boolean, onChange: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).toggleable(on, role = Role.Switch, onValueChange = onChange).heightIn(min = 52.dp),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
) {
    Text(text, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
    DdmSwitch(on, null)
}

@Composable
private fun useTitle(origin: String, uses: Set<Use>): String {
    val site = ltr(origin.removePrefix("https://"))
    return when {
        uses == setOf(Use.LOCATION) -> stringResource(R.string.browser_ask_location, site)
        uses == setOf(Use.CAMERA) -> stringResource(R.string.browser_ask_camera, site)
        uses == setOf(Use.MICROPHONE) -> stringResource(R.string.browser_ask_microphone, site)
        uses == setOf(Use.PROTECTED_VIDEO) -> stringResource(R.string.browser_ask_protected, site)
        else -> stringResource(R.string.browser_ask_both, site)
    }
}

@Composable
private fun useText(uses: Set<Use>): String? = if (Use.PROTECTED_VIDEO in uses) stringResource(R.string.browser_ask_protected_text) else null

// ---- leaving ------------------------------------------------------------------------------------

@Composable
internal fun LeaveDialog(b: Browser, ask: AskLeave) = OneDialog(
    onDismiss = { b.dismiss(ask) },
    title = ask.app?.let { stringResource(R.string.browser_leave_to, it) } ?: stringResource(R.string.browser_leave),
    text = ask.from?.let { stringResource(R.string.browser_leave_text, ltr(it)) },
    buttons = listOf(
        DialogButton(stringResource(R.string.browser_stay)) { b.dismiss(ask) },
        DialogButton(stringResource(R.string.action_open)) {
            ask.leave()
            b.dismiss(ask)
        },
    ),
)

@Composable
internal fun MagnetDialog(b: Browser, ask: AskMagnet, onAdd: (String) -> Unit) = OneDialog(
    onDismiss = { b.dismiss(ask) }, title = stringResource(R.string.browser_magnet), text = ask.name ?: stringResource(R.string.browser_magnet_text),
    buttons = listOf(
        DialogButton(stringResource(R.string.action_cancel)) { b.dismiss(ask) },
        DialogButton(stringResource(R.string.action_add_torrent)) {
            b.dismiss(ask)
            onAdd(ask.link)
        },
    ),
)

// ---- a page's own questions -----------------------------------------------------------------------

@Composable
internal fun PageDialog(b: Browser, ask: AskPage) {
    var text by remember(ask) { mutableStateOf(ask.given) }
    fun reply(answer: String?) {
        ask.reply(answer)
        b.dismiss(ask)
    }
    val from = ask.host?.let { ltr(it) } ?: stringResource(R.string.browser_this_page)
    OneDialog(
        onDismiss = { reply(null) },
        title = if (ask.kind == AskPage.Kind.LEAVE) stringResource(R.string.browser_page_leave) else stringResource(R.string.browser_page_says, from),
        text = if (ask.kind == AskPage.Kind.LEAVE) stringResource(R.string.browser_page_leave_text) else ask.text.ifBlank { null },
        buttons = when (ask.kind) {
            AskPage.Kind.SAYS -> listOf(DialogButton(stringResource(R.string.action_ok)) { reply("") })
            AskPage.Kind.LEAVE -> listOf(DialogButton(stringResource(R.string.browser_stay)) { reply(null) }, DialogButton(stringResource(R.string.browser_page_leave_yes)) { reply("") })
            else -> listOf(DialogButton(stringResource(R.string.action_cancel)) { reply(null) }, DialogButton(stringResource(R.string.action_ok)) { reply(text) })
        },
    ) {
        if (ask.kind == AskPage.Kind.PROMPT) {
            OutlinedTextField(
                text, { text = it.take(2_000) }, Modifier.fillMaxWidth().padding(top = 4.dp), singleLine = true,
                colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = Ddm.colors.accent, cursorColor = Ddm.colors.accent),
            )
        }
        // A page that asks again and again can be told to stop.
        if (ask.again) Choice(stringResource(R.string.browser_page_mute), false) {
            ask.tab?.let(b::mute)
            reply(null)
        }
    }
}

/** A site's own sign-in, asked before it shows anything: given to it once, never kept. */
@Composable
internal fun SignInDialog(b: Browser, ask: AskSignIn) {
    var name by remember(ask) { mutableStateOf("") }
    var password by remember(ask) { mutableStateOf("") }
    val colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = Ddm.colors.accent, cursorColor = Ddm.colors.accent, focusedLabelColor = Ddm.colors.accent)
    OneDialog(
        onDismiss = { b.dismiss(ask) }, title = stringResource(R.string.browser_sign_in, ltr(ask.host)),
        text = stringResource(if (ask.secure) R.string.browser_sign_in_text else R.string.browser_sign_in_open),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel)) { b.dismiss(ask) },
            DialogButton(stringResource(R.string.browser_sign_in_yes)) {
                ask.reply(name, password)
                b.dismiss(ask)
            },
        ),
    ) {
        OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.browser_sign_in_name)) }, singleLine = true, colors = colors)
        OutlinedTextField(
            password, { password = it }, Modifier.fillMaxWidth().padding(top = 8.dp), label = { Text(stringResource(R.string.browser_sign_in_password)) }, singleLine = true,
            visualTransformation = PasswordVisualTransformation(), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password), colors = colors,
        )
    }
}

/** The page asks for files: Android's picker shows, and what is picked there goes to the page alone. */
@Composable
internal fun FilesAsk(b: Browser, ask: AskFiles) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        ask.reply(android.webkit.WebChromeClient.FileChooserParams.parseResult(r.resultCode, r.data) ?: several(r.resultCode, r.data))
        b.dismiss(ask)
    }
    LaunchedEffect(ask) {
        val many = ask.params.mode == android.webkit.WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE
        val intent = runCatching { ask.params.createIntent().apply { if (many) putExtra(android.content.Intent.EXTRA_ALLOW_MULTIPLE, true) } }.getOrNull()
        if (intent == null || runCatching { launcher.launch(intent) }.isFailure) b.dismiss(ask)
    }
}

/** Several files picked come in the answer's clip, which older web views don't read. */
private fun several(code: Int, data: android.content.Intent?): Array<android.net.Uri>? {
    val clip = data?.clipData?.takeIf { code == android.app.Activity.RESULT_OK && it.itemCount > 0 } ?: return null
    return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }.toTypedArray().takeIf { it.isNotEmpty() }
}

// ---- held down ------------------------------------------------------------------------------------

@androidx.compose.runtime.Immutable
class HeldDeeds(
    val open: (String, Into) -> Unit = { _, _ -> },
    val save: (String) -> Unit = {},
    val copy: (String) -> Unit = {},
    val share: (String) -> Unit = {},
    /** Every file of the link's kind that the page links to; null when the link is no file. */
    val all: (() -> Unit)? = null,
)

/** A link or a picture held down. */
@Composable
fun HeldContent(held: Held, deeds: HeldDeeds) {
    val link = held.link
    val picture = held.picture
    // A mail address or another app's link is copied and shared; it is no page and no file.
    val web = Address.isWeb(link)
    SheetTitle(held.text ?: stringResource(if (link == null) R.string.browser_a_picture else R.string.browser_a_link), link ?: picture)
    if (link != null) {
        if (web) {
            Deed(Icons.Rounded.Tab, R.string.browser_open_tab, onClick = { deeds.open(link, Into.TAB) })
            Deed(Icons.Rounded.VisibilityOff, R.string.browser_open_private, onClick = { deeds.open(link, Into.PRIVATE) })
            Deed(Icons.Rounded.Download, R.string.browser_save_link, onClick = { deeds.save(link) })
        }
        deeds.all?.let { Deed(Icons.Rounded.SelectAll, R.string.browser_save_all_kind, R.string.browser_save_all_kind_text, onClick = it) }
        Deed(Icons.Rounded.ContentCopy, R.string.action_copy_link, onClick = { deeds.copy(link) })
        Deed(Icons.Rounded.Share, R.string.browser_share_link, onClick = { deeds.share(link) })
    }
    if (picture != null) {
        Deed(Icons.Rounded.Image, R.string.browser_save_picture, onClick = { deeds.save(picture) })
        Deed(Icons.AutoMirrored.Rounded.OpenInNew, R.string.browser_open_picture, onClick = { deeds.open(picture, Into.TAB) })
        if (link == null) {
            Deed(Icons.Rounded.ContentCopy, R.string.action_copy_link, onClick = { deeds.copy(picture) })
            Deed(Icons.Rounded.PhotoLibrary, R.string.browser_all_pictures, onClick = { deeds.all?.invoke() })
        }
    }
    Spacer(Modifier.height(12.dp))
}

/** A short line over the page: something it did by itself was held back ([files]: more files, else a window), and may be allowed. */
@Composable
fun HeldLine(files: Boolean, onAllow: () -> Unit, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    Row(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.Center,
    ) {
        Row(
            Modifier
                .nightCapsule()
                .padding(start = 20.dp, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(if (files) Icons.Rounded.Download else Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = c.amber, modifier = Modifier.size(20.dp))
            Text(
                stringResource(if (files) R.string.browser_files_held else R.string.browser_window_held), style = MaterialTheme.typography.bodyMedium, color = c.onSky,
                modifier = Modifier.weight(1f, fill = false).padding(horizontal = 12.dp, vertical = 10.dp),
            )
            androidx.compose.material3.TextButton(onClick = onAllow, modifier = Modifier.testTag("browser-allow-held")) {
                Text(stringResource(R.string.action_allow), style = MaterialTheme.typography.labelLarge, color = c.head)
            }
        }
    }
}
