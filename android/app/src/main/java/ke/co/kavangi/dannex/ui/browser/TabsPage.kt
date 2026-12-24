package ke.co.kavangi.dannex.ui.browser

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ViewList
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Restore
import androidx.compose.material.icons.rounded.TabUnselected
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.TabRecord
import ke.co.kavangi.dannex.ui.Width
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingAction
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SwipeAction
import ke.co.kavangi.dannex.ui.oneui.SwipeRow
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import ke.co.kavangi.dannex.ui.windowWidth
import kotlinx.coroutines.launch

/** A tab as the grid shows it. */
@Immutable
data class TabLook(val id: Long, val title: String, val host: String, val picture: Bitmap? = null, val icon: Bitmap? = null, val current: Boolean = false, val start: Boolean = false)

@Immutable
class TabsDeeds(
    val pick: (Long) -> Unit = {},
    val close: (Long) -> Unit = {},
    val new: () -> Unit = {},
    val side: (isPrivate: Boolean) -> Unit = {},
    val asList: (Boolean) -> Unit = {},
    val more: () -> Unit = {},
    val back: () -> Unit = {},
)

@Composable
internal fun TabsPage(b: Browser, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    val s by b.settings.flow.collectAsStateWithLifecycle()
    var isPrivate by rememberSaveable { mutableStateOf(b.current?.isPrivate == true) }
    var more by remember { mutableStateOf(false) }
    val shown = b.tabs.filter { it.isPrivate == isPrivate }
    LaunchedEffect(isPrivate, shown.size) { shown.forEach { b.pictures.load(it) } }
    val tabs = shown.map { t ->
        TabLook(
            t.id, t.title.ifBlank { if (t.isStart) "" else Address.shown(t.url) }, Address.host(t.url).orEmpty(), t.picture,
            t.icon ?: b.iconOf(t.host), t === b.current, t.isStart,
        )
    }
    TabsContent(
        tabs, b.tabs.count { !it.isPrivate }, b.tabs.count { it.isPrivate }, isPrivate, s.tabsAsList,
        TabsDeeds(
            pick = { id ->
                b.tabs.firstOrNull { it.id == id }?.let(b::select)
                onClose()
            },
            close = { id -> b.tabs.firstOrNull { it.id == id }?.let { b.close(it) } },
            new = {
                b.open(isPrivate = isPrivate)
                onClose()
            },
            side = { isPrivate = it },
            asList = { on -> scope.launch { b.settings.update { it.copy(tabsAsList = on) } } },
            more = { more = true },
            back = onClose,
        ),
    )
    if (more) {
        ClosedSheet(
            closed = if (isPrivate) emptyList() else b.closed.toList(), icon = { b.iconOf(it) }, open = shown.any { !it.isStart },
            onReopen = {
                more = false
                b.reopen(it)
                onClose()
            },
            onCloseAll = {
                more = false
                b.closeAll(isPrivate)
            },
            onDismiss = { more = false },
        )
    }
}

@Composable
fun TabsContent(tabs: List<TabLook>, usual: Int, privates: Int, isPrivate: Boolean, asList: Boolean, deeds: TabsDeeds) {
    val c = Ddm.colors
    val columns = when (windowWidth()) {
        Width.COMPACT -> 2
        Width.MEDIUM -> 3
        Width.EXPANDED -> 4
    }
    OverPage {
        LargeTitleScreen(
            title = stringResource(R.string.browser_tabs_title),
            navigation = { BackButton(deeds.back) }, subScreen = true,
            actions = {
                if (asList) ActionIcon(Icons.Rounded.GridView, stringResource(R.string.browser_tabs_grid), tint = c.text) { deeds.asList(false) }
                else ActionIcon(Icons.AutoMirrored.Rounded.ViewList, stringResource(R.string.browser_tabs_list), tint = c.text) { deeds.asList(true) }
                ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.action_more), tint = c.text, onClick = deeds.more)
            },
            bottomSpace = 104.dp,
        ) {
            item(key = "sides", contentType = "sides") { Sides(usual, privates, isPrivate, deeds.side) }
            if (tabs.isEmpty()) {
                item(key = "empty", contentType = "empty") {
                    EmptyState(
                        stringResource(if (isPrivate) R.string.browser_no_private_title else R.string.browser_no_tabs_title),
                        stringResource(if (isPrivate) R.string.browser_private_keeps else R.string.browser_start_text), scene = Scene.SEARCH,
                    )
                }
            } else if (asList) {
                list(tabs, deeds)
            } else {
                grid(tabs, columns, isPrivate, deeds)
            }
        }
        Box(Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = 18.dp)) {
            FloatingAction(Icons.Rounded.Add, stringResource(if (isPrivate) R.string.browser_new_private else R.string.browser_new_tab), deeds.new, Modifier.testTag("browser-new-tab"))
        }
    }
}

/** The usual tabs, or the private ones: a switch with two places. */
@Composable
private fun Sides(usual: Int, privates: Int, isPrivate: Boolean, onSide: (Boolean) -> Unit) {
    val c = Ddm.colors
    Row(
        Readable.padding(horizontal = 12.dp, vertical = 8.dp).clip(CircleShape).background(c.card).padding(4.dp).selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for (side in listOf(false, true)) {
            val on = side == isPrivate
            Box(
                Modifier
                    .weight(1f)
                    .heightIn(min = 48.dp)
                    .clip(CircleShape)
                    .then(if (on) if (side) Modifier.background(c.skyBrush()) else Modifier.background(c.accentSoft) else Modifier)
                    .selectable(selected = on, role = Role.Tab) { onSide(side) }
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    stringResource(if (side) R.string.browser_side_private else R.string.browser_side_usual, numeral(if (side) privates else usual)),
                    style = MaterialTheme.typography.labelLarge, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    color = when {
                        on && side -> c.onSky
                        on -> c.accent
                        else -> c.textSecondary
                    },
                )
            }
        }
    }
}

private fun LazyListScope.grid(tabs: List<TabLook>, columns: Int, isPrivate: Boolean, deeds: TabsDeeds) {
    val rows = tabs.chunked(columns)
    itemsIndexed(rows, key = { _, r -> "row-${r.first().id}" }, contentType = { _, _ -> "tabs" }) { _, row ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 5.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            for (t in row) TabTile(t, isPrivate, deeds, Modifier.weight(1f))
            repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}

@Composable
private fun TabTile(t: TabLook, isPrivate: Boolean, deeds: TabsDeeds, modifier: Modifier) {
    val c = Ddm.colors
    val shape = RoundedCornerShape(20.dp)
    val title = t.title.ifEmpty { stringResource(R.string.browser_start_page) }
    val ink = if (isPrivate) c.onSky else c.text
    Column(
        modifier
            .clip(shape)
            .background(if (isPrivate) c.sky else c.card)
            .border(if (t.current) 2.4.dp else 0.7.dp, if (t.current) c.accent else c.divider, shape)
            .selectable(selected = t.current, role = Role.Tab) { deeds.pick(t.id) }
            .testTag("browser-tile"),
    ) {
        Row(Modifier.fillMaxWidth().padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            if (t.start) HomeIcon(22.dp, isPrivate) else SiteIcon(t.host.ifEmpty { title }, t.icon, 22.dp, isPrivate)
            Spacer(Modifier.width(8.dp))
            Text(title, style = MaterialTheme.typography.labelMedium, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            CloseTab(title, ink) { deeds.close(t.id) }
        }
        PagePicture(t.picture, t.host.ifEmpty { title }, Modifier.fillMaxWidth().aspectRatio(0.92f), t.icon, t.start)
    }
}

@Composable
private fun CloseTab(title: String, ink: androidx.compose.ui.graphics.Color, onClick: () -> Unit) {
    val label = stringResource(R.string.browser_close_tab, title)
    Box(
        Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Rounded.Close, contentDescription = null, tint = ink, modifier = Modifier.size(19.dp)) }
}

private fun LazyListScope.list(tabs: List<TabLook>, deeds: TabsDeeds) {
    itemsIndexed(tabs, key = { _, t -> t.id }, contentType = { _, _ -> "tab" }) { i, t ->
        val c = Ddm.colors
        val title = t.title.ifEmpty { stringResource(R.string.browser_start_page) }
        val close = SwipeAction(stringResource(R.string.action_close), Icons.Rounded.Close, c.bad, leaves = true) { deeds.close(t.id) }
        CardSegment(i, tabs.size) {
            if (i > 0) Divider()
            SwipeRow(toEnd = close, toStart = close) {
                OneRow(
                    title = title, summary = t.host.takeIf { it.isNotEmpty() }?.let(::ltr), summaryAccent = t.current,
                    leading = { if (t.start) HomeIcon() else SiteIcon(t.host.ifEmpty { title }, t.icon) }, trailing = { CloseTab(title, c.textSecondary) { deeds.close(t.id) } },
                    titleMaxLines = 1, onClick = { deeds.pick(t.id) },
                )
            }
        }
    }
}

/** Tabs closed lately, and closing them all. */
@Composable
fun ClosedSheet(
    closed: List<TabRecord>,
    icon: @Composable (String?) -> Bitmap?,
    open: Boolean,
    onReopen: (TabRecord) -> Unit,
    onCloseAll: () -> Unit,
    onDismiss: () -> Unit,
) = Sheet(onDismiss) {
    OneRow(
        stringResource(R.string.browser_close_all), enabled = open,
        leading = { Icon(Icons.Rounded.TabUnselected, contentDescription = null, tint = Ddm.colors.bad, modifier = Modifier.size(24.dp)) }, onClick = onCloseAll,
    )
    if (closed.isNotEmpty()) {
        Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Restore, contentDescription = null, tint = Ddm.colors.textSecondary, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(pluralStringResource(R.plurals.browser_closed, closed.size, numeral(closed.size)), style = MaterialTheme.typography.labelMedium, color = Ddm.colors.textSecondary)
        }
        for (r in closed) {
            val host = Address.host(r.url)
            OneRow(
                title = r.title.ifBlank { Address.shown(r.url) }, summary = host?.let(::ltr), titleMaxLines = 1,
                leading = { SiteIcon(host.orEmpty(), icon(host)) }, onClick = { onReopen(r) },
            )
        }
    }
}
