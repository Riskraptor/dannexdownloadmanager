package ke.co.kavangi.dannex.ui.browser

import android.graphics.Bitmap
import android.text.format.DateFormat
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.concurrent.TimeUnit
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.BookmarkEntity
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.BrowserDb
import ke.co.kavangi.dannex.browser.VisitEntity
import ke.co.kavangi.dannex.browser.forget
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
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SwipeAction
import ke.co.kavangi.dannex.ui.oneui.SwipeRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch

@Composable
internal fun HistoryPage(b: Browser, onOpen: (String, Into) -> Unit, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    val dao = b.db.history()
    val s by b.settings.flow.collectAsStateWithLifecycle()
    var query by rememberSaveable { mutableStateOf("") }
    var held by remember { mutableStateOf<VisitEntity?>(null) }
    var clearing by remember { mutableStateOf(false) }
    val visits by remember(query.trim()) {
        if (query.isBlank()) dao.observe(MOST) else dao.search(BrowserDb.like(query), MOST)
    }.collectAsStateWithLifecycle(null)
    val any by remember(b) { if (query.isBlank()) flowOf(emptyList()) else dao.observe(1) }.collectAsStateWithLifecycle(emptyList())

    OverPage {
        HistoryContent(
            visits = visits.orEmpty(), read = visits != null, on = s.history, query = query, today = b.today(), icon = { b.iconOf(it) },
            onQuery = { query = it }, onBack = onClose, onClear = if (!visits.isNullOrEmpty() || any.isNotEmpty()) ({ clearing = true }) else null,
            onPick = { onOpen(it.url, Into.HERE) }, onHold = { held = it }, onRemove = { v -> scope.launch { dao.delete(v.id) } },
        )
    }
    held?.let { v ->
        Sheet({ held = null }) {
            fun then(f: () -> Unit): () -> Unit = {
                held = null
                f()
            }
            SheetTitle(v.title.ifBlank { Address.shown(v.url) }, v.url)
            Deed(Icons.Rounded.Tab, R.string.browser_open_tab, onClick = then { onOpen(v.url, Into.TAB) })
            Deed(Icons.Rounded.VisibilityOff, R.string.browser_open_private, onClick = then { onOpen(v.url, Into.PRIVATE) })
            Deed(Icons.Rounded.Bookmarks, R.string.browser_bookmark, onClick = then {
                scope.launch {
                    val marks = b.db.bookmarks()
                    if (marks.find(v.url) == null) {
                        marks.insert(BookmarkEntity(title = v.title.ifBlank { Address.shown(v.url) }, url = v.url, position = marks.nextPlace(0), addedAt = System.currentTimeMillis()))
                    }
                }
            })
            Deed(Icons.Rounded.Delete, R.string.action_remove, tint = Ddm.colors.bad, onClick = then { scope.launch { dao.delete(v.id) } })
        }
    }
    if (clearing) {
        ClearDialog(onDismiss = { clearing = false }) { since, sites ->
            clearing = false
            b.forget(since, sites)
        }
    }
}

/** What to clear: how far back, and whether the sites' own things go with it. */
@Composable
fun ClearDialog(onDismiss: () -> Unit, onClear: (since: Long, sites: Boolean) -> Unit) {
    var back by rememberSaveable { mutableStateOf(0) }
    var sites by rememberSaveable { mutableStateOf(false) }
    OneDialog(
        onDismiss = onDismiss, title = stringResource(R.string.browser_clear_title),
        buttons = listOf(
            DialogButton(stringResource(R.string.action_cancel), onClick = onDismiss),
            DialogButton(stringResource(R.string.action_clear), destructive = true) { onClear(since(back), sites) },
        ),
    ) {
        listOf(R.string.browser_clear_hour, R.string.browser_clear_today, R.string.browser_clear_week, R.string.browser_clear_all).forEachIndexed { i, text ->
            OneRow(
                stringResource(text),
                leading = { androidx.compose.material3.RadioButton(selected = back == i, onClick = null, colors = androidx.compose.material3.RadioButtonDefaults.colors(selectedColor = Ddm.colors.accent)) },
                onClick = { back = i },
            )
        }
        Divider()
        SwitchRow(stringResource(R.string.browser_clear_sites), sites, { sites = it }, summary = stringResource(R.string.browser_clear_sites_text))
    }
}

/** The moment "the last hour", "today", "the last seven days" or "everything" begins. */
private fun since(back: Int): Long {
    val now = System.currentTimeMillis()
    return when (back) {
        0 -> now - TimeUnit.HOURS.toMillis(1)
        1 -> Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }.timeInMillis
        2 -> now - TimeUnit.DAYS.toMillis(7)
        else -> 0L
    }
}

@Composable
fun HistoryContent(
    visits: List<VisitEntity>,
    read: Boolean,
    on: Boolean,
    query: String,
    today: Long,
    icon: @Composable (String?) -> Bitmap?,
    onQuery: (String) -> Unit = {},
    onBack: () -> Unit = {},
    onClear: (() -> Unit)? = null,
    onPick: (VisitEntity) -> Unit = {},
    onHold: (VisitEntity) -> Unit = {},
    onRemove: (VisitEntity) -> Unit = {},
) {
    val c = Ddm.colors
    val context = LocalContext.current
    val locale = latinDigits()
    val time = remember(context, locale) {
        SimpleDateFormat(if (DateFormat.is24HourFormat(context)) "HH:mm" else DateFormat.getBestDateTimePattern(locale, "hmma"), locale)
    }
    val day = remember(locale) { SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, "EEEEdMMMM"), locale) }
    val days = remember(visits) { visits.groupBy { it.day }.entries.sortedByDescending { it.key } }
    LargeTitleScreen(
        title = stringResource(R.string.browser_history), navigation = { BackButton(onBack) }, bottomSpace = 24.dp,
        actions = { if (onClear != null) ActionIcon(Icons.Rounded.DeleteSweep, stringResource(R.string.browser_clear_title), tint = c.text, onClick = onClear) },
    ) {
        if (visits.isNotEmpty() || query.isNotEmpty()) item(key = "search", contentType = "search") { SearchPill(query, stringResource(R.string.browser_history_search), onQuery) }
        if (!on && visits.isNotEmpty()) item(key = "off", contentType = "note") { Note(Icons.Rounded.VisibilityOff, stringResource(R.string.browser_history_off), c.textSecondary) }
        if (read && visits.isEmpty()) {
            item(key = "empty", contentType = "empty") {
                if (query.isBlank() && !on) EmptyState(stringResource(R.string.browser_history_off_title), stringResource(R.string.browser_history_off_text), scene = Scene.SEARCH)
                else if (query.isBlank()) EmptyState(stringResource(R.string.browser_no_history), stringResource(R.string.browser_no_history_text), scene = Scene.SEARCH)
                else EmptyState(stringResource(R.string.settings_search_none_title, query.trim()), stringResource(R.string.settings_search_none_text), scene = Scene.SEARCH)
            }
        }
        for ((d, list) in days) {
            item(key = "day-$d", contentType = "day") {
                SectionHeader(
                    when (d) {
                        today -> stringResource(R.string.browser_today)
                        today - 1 -> stringResource(R.string.browser_yesterday)
                        else -> day.format(Date(list.first().at))
                    },
                )
            }
            itemsIndexed(list, key = { _, v -> v.id }, contentType = { _, _ -> "visit" }) { i, v ->
                val host = Address.host(v.url)
                val remove = SwipeAction(stringResource(R.string.action_remove), Icons.Rounded.Delete, c.bad, leaves = true) { onRemove(v) }
                CardSegment(i, list.size, Modifier.testTag("browser-visit")) {
                    if (i > 0) Divider()
                    SwipeRow(toEnd = remove, toStart = remove) {
                        OneRow(
                            title = v.title.ifBlank { ltr(Address.shown(v.url)) }, summary = ltr(host.orEmpty()), titleMaxLines = 1,
                            leading = { SiteIcon(host.orEmpty(), icon(host)) },
                            trailing = { Text(time.format(Date(v.at)), style = Ddm.figures, color = c.textSecondary) },
                            onLongClick = { onHold(v) }, onClick = { onPick(v) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun SearchPill(query: String, hint: String, onChange: (String) -> Unit) {
    val c = Ddm.colors
    Row(
        Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(CircleShape).background(c.card).heightIn(min = 52.dp).padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(12.dp))
        Box(Modifier.weight(1f).padding(vertical = 14.dp)) {
            if (query.isEmpty()) Text(hint, style = MaterialTheme.typography.bodyLarge, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value = query, onValueChange = onChange, singleLine = true, textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                cursorBrush = SolidColor(c.accent), keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = hint },
            )
        }
        if (query.isNotEmpty()) ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_clear_search), tint = c.textSecondary) { onChange("") } else Spacer(Modifier.width(12.dp))
    }
}

private const val MOST = 1_500
