package ke.co.kavangi.dannex.ui.browser

import android.content.ClipDescription
import android.content.ClipboardManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.NorthEast
import androidx.compose.material.icons.rounded.NorthWest
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.BrowserDb
import ke.co.kavangi.dannex.browser.Known
import ke.co.kavangi.dannex.browser.Meant
import ke.co.kavangi.dannex.browser.SearchEngine
import ke.co.kavangi.dannex.browser.Suggestions
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** Something offered under the field while typing. */
data class Offer(val page: Known, /** It is open already: that tab is gone to. */ val tab: Tab? = null)

/** The address field opened for typing, over the page. */
@Composable
fun AddressPage(b: Browser, t: Tab, onClose: () -> Unit) {
    val context = LocalContext.current
    var text by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        val at = Address.editable(t.url)
        mutableStateOf(TextFieldValue(at, TextRange(0, at.length)))
    }
    val untouched = text.text == Address.editable(t.url)
    val offers by produceState(emptyList<Offer>(), text.text) {
        if (untouched) {
            value = emptyList()
            return@produceState
        }
        delay(60)
        value = b.offers(text.text, t)
    }
    // Only that there is something to paste is looked at: its words are read when the person taps it.
    val clip = remember { context.getSystemService(ClipboardManager::class.java) }
    val pasteable = remember {
        runCatching { clip?.primaryClipDescription?.let { it.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) || it.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML) } }.getOrNull() == true
    }
    fun go(what: String) {
        if (what.isBlank()) return
        onClose()
        b.typed(what, t)
    }
    Quietly(t.isPrivate) {
        AddressContent(
            text = text, onText = { text = it }, engine = b.settings.flow.collectAsState().value.engine, isPrivate = t.isPrivate,
            offers = offers, icon = { host -> b.iconOf(host) }, untouched = untouched,
            onPaste = if (pasteable) {
                { clip?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()?.trim()?.let(::go) }
            } else {
                null
            },
            onGo = { go(text.text) },
            onOffer = { o ->
                onClose()
                val open = o.tab
                if (open != null) b.select(open) else b.go(t, o.page.url)
            },
            onFill = { text = TextFieldValue(it, TextRange(it.length)) },
            onClose = onClose,
        )
    }
}

/** What is offered for [typed]: open tabs, history and bookmarks of this phone. No site is asked anything. */
private suspend fun Browser.offers(typed: String, t: Tab): List<Offer> {
    if (typed.isBlank() || !settings.flow.value.suggest) return emptyList()
    val open = tabs.filter { it !== t && !it.isStart && it.isPrivate == t.isPrivate }
    return withContext(Dispatchers.IO) {
        val first = typed.trim().split(Regex("\\s+")).maxBy { it.length }.removePrefix("https://").removePrefix("http://").removePrefix("www.")
        val visited = db.history().matching(BrowserDb.like(first), 200)
        val kept = db.bookmarks().all().mapNotNull { m -> m.url?.let { Known(it, m.title, bookmark = true) } }
        val here = open.map { Known(it.url, it.title, it.at, 1) }
        Suggestions.of(typed, here + visited + kept, System.currentTimeMillis()).map { k -> Offer(k, open.firstOrNull { Address.samePage(it.url, k.url) }) }
    }
}

/** In a private tab the keyboard is asked to learn nothing from what is typed. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun Quietly(isPrivate: Boolean, content: @Composable () -> Unit) {
    if (!isPrivate) return content()
    InterceptPlatformTextInput(
        interceptor = { request, next ->
            next.startInputMethod(
                object : PlatformTextInputMethodRequest {
                    override fun createInputConnection(outAttributes: EditorInfo): InputConnection =
                        request.createInputConnection(outAttributes).also { outAttributes.imeOptions = outAttributes.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING }
                },
            )
        },
        content = content,
    )
}

@Composable
fun AddressContent(
    text: TextFieldValue,
    onText: (TextFieldValue) -> Unit,
    engine: SearchEngine,
    isPrivate: Boolean,
    offers: List<Offer>,
    untouched: Boolean,
    icon: @Composable (String?) -> android.graphics.Bitmap?,
    onPaste: (() -> Unit)?,
    onGo: () -> Unit,
    onOffer: (Offer) -> Unit,
    onFill: (String) -> Unit,
    onClose: () -> Unit,
) {
    val c = Ddm.colors
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    OverPage(if (isPrivate) c.sky else c.page) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.statusBars.union(WindowInsets.displayCutout))) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides if (isPrivate) c.onSky else c.text) { BackButton(onClose) }
                Field(text, onText, isPrivate, focus, onGo, Modifier.weight(1f).padding(end = 8.dp))
            }
            val typed = text.text.trim()
            val meant = if (untouched) null else Address.meant(typed, engine)
            val rows = buildList<@Composable () -> Unit> {
                if (untouched && onPaste != null) add {
                    OneRow(
                        stringResource(R.string.browser_paste_go), Modifier.testTag("browser-paste"),
                        leading = { Sign(Icons.Rounded.ContentPaste) }, onClick = onPaste,
                    )
                }
                if (meant != null) add {
                    OneRow(
                        title = if (meant is Meant.Page) ltr(typed) else typed,
                        summary = if (meant is Meant.Page) stringResource(R.string.browser_open_address) else stringResource(R.string.browser_search_with, engine.title),
                        leading = { if (meant is Meant.Page) SiteIcon(Address.host(meant.url).orEmpty(), icon(Address.host(meant.url))) else Sign(Icons.Rounded.Search) },
                        titleMaxLines = 1, onClick = onGo,
                    )
                }
                for (o in offers) add {
                    val host = Address.host(o.page.url)
                    OneRow(
                        title = o.page.title.ifBlank { ltr(host.orEmpty()) },
                        summary = if (o.tab != null) stringResource(R.string.browser_switch_tab) else ltr(o.page.url.substringAfter("://").removePrefix("www.").trimEnd('/').take(120)),
                        summaryAccent = o.tab != null,
                        leading = { SiteIcon(host.orEmpty(), icon(host)) },
                        trailing = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (o.tab != null) Icon(Icons.Rounded.Tab, contentDescription = null, tint = c.accent, modifier = Modifier.size(20.dp))
                                else if (o.page.bookmark) Icon(Icons.Rounded.Star, contentDescription = stringResource(R.string.browser_bookmarked), tint = c.accent, modifier = Modifier.size(18.dp))
                                if (o.tab == null) ActionIcon(if (LocalLayoutDirection.current == LayoutDirection.Rtl) Icons.Rounded.NorthEast else Icons.Rounded.NorthWest, stringResource(R.string.browser_fill), tint = c.textSecondary) { onFill(o.page.url) }
                            }
                        },
                        titleMaxLines = 1, summaryMaxLines = 1, onClick = { onOffer(o) },
                    )
                }
            }
            LazyColumn(
                Modifier.fillMaxWidth().weight(1f).windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime)),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                itemsIndexed(rows) { i, row ->
                    CardSegment(i, rows.size) {
                        if (i > 0) Divider()
                        row()
                    }
                }
            }
        }
    }
}

@Composable
private fun Sign(icon: androidx.compose.ui.graphics.vector.ImageVector) {
    val c = Ddm.colors
    Box(Modifier.size(40.dp).clip(CircleShape).background(c.accentSoft), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = c.accent, modifier = Modifier.size(21.dp))
    }
}

@Composable
private fun Field(text: TextFieldValue, onText: (TextFieldValue) -> Unit, isPrivate: Boolean, focus: FocusRequester, onGo: () -> Unit, modifier: Modifier) {
    val c = Ddm.colors
    val hint = stringResource(R.string.browser_address_hint)
    val ink = if (isPrivate) c.onSky else c.text
    val quiet = if (isPrivate) c.onSkySecondary else c.textSecondary
    Row(
        modifier.clip(CircleShape).background(if (isPrivate) c.onSky.copy(alpha = 0.10f) else c.card).heightIn(min = 52.dp).padding(start = 18.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.weight(1f).padding(vertical = 14.dp)) {
            if (text.text.isEmpty()) Text(hint, style = MaterialTheme.typography.bodyLarge, color = quiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value = text,
                onValueChange = onText,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = ink),
                cursorBrush = SolidColor(if (isPrivate) c.amber else c.accent),
                keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { onGo() }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = hint }.testTag("browser-field"),
            )
        }
        if (text.text.isNotEmpty()) {
            ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_clear), tint = quiet) { onText(TextFieldValue("")) }
        } else {
            Spacer(Modifier.width(12.dp))
        }
    }
}
