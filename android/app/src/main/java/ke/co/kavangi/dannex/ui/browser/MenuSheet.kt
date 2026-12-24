package ke.co.kavangi.dannex.ui.browser

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DesktopWindows
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FindInPage
import androidx.compose.material.icons.rounded.FormatSize
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Print
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.BrowserSettings
import ke.co.kavangi.dannex.browser.Finding
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm

/** The browser's menu; without a page ([page] false: the start page) only what makes sense there. */
@Immutable
data class MenuLook(val page: Boolean, val title: String = "", val host: String = "", val bookmarked: Boolean = false, val desktop: Boolean = false, val textSize: Int = 100)

@Immutable
class MenuDeeds(
    val share: () -> Unit = {},
    val bookmark: () -> Unit = {},
    val find: () -> Unit = {},
    val print: () -> Unit = {},
    val desktop: (Boolean) -> Unit = {},
    val textSize: (Int) -> Unit = {},
    val newTab: () -> Unit = {},
    val newPrivate: () -> Unit = {},
    val bookmarks: () -> Unit = {},
    val history: () -> Unit = {},
    val start: () -> Unit = {},
    val downloads: () -> Unit = {},
    val settings: () -> Unit = {},
)

@Composable
fun MenuContent(look: MenuLook, deeds: MenuDeeds) {
    if (look.page) {
        Column(Modifier.padding(horizontal = 24.dp, vertical = 4.dp)) {
            Text(look.title.ifBlank { ltr(look.host) }, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (look.title.isNotBlank()) Text(ltr(look.host), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp)) {
            Quick(Icons.Rounded.Share, stringResource(R.string.action_share), Modifier.weight(1f), onClick = deeds.share)
            Quick(
                if (look.bookmarked) Icons.Rounded.Star else Icons.Rounded.StarBorder,
                stringResource(if (look.bookmarked) R.string.browser_bookmarked else R.string.browser_bookmark), Modifier.weight(1f), on = look.bookmarked, onClick = deeds.bookmark,
            )
            Quick(Icons.Rounded.FindInPage, stringResource(R.string.browser_find), Modifier.weight(1f), onClick = deeds.find)
            Quick(Icons.Rounded.Print, stringResource(R.string.browser_print), Modifier.weight(1f), onClick = deeds.print)
        }
    }
    Line(Icons.Rounded.Add, R.string.browser_new_tab, deeds.newTab)
    Line(Icons.Rounded.VisibilityOff, R.string.browser_new_private, deeds.newPrivate)
    Divider()
    if (look.page) {
        SwitchRow(
            stringResource(R.string.browser_desktop), look.desktop, deeds.desktop, summary = stringResource(R.string.browser_desktop_text),
            leading = { Sign(Icons.Rounded.DesktopWindows) },
        )
        TextSizeRow(look.textSize, deeds.textSize)
        Divider()
    }
    Line(Icons.Rounded.Bookmarks, R.string.browser_bookmarks, deeds.bookmarks)
    Line(Icons.Rounded.History, R.string.browser_history, deeds.history)
    if (look.page) {
        Line(Icons.Rounded.Home, R.string.browser_start_page, deeds.start)
        Line(Icons.Rounded.Download, R.string.tab_phone, deeds.downloads)
    }
    Line(Icons.Rounded.Settings, R.string.browser_settings, deeds.settings)
    Spacer(Modifier.height(12.dp))
}

@Composable
private fun Sign(icon: ImageVector) = Icon(icon, contentDescription = null, tint = Ddm.colors.textSecondary, modifier = Modifier.size(24.dp))

@Composable
private fun Line(icon: ImageVector, text: Int, onClick: () -> Unit) = OneRow(stringResource(text), leading = { Sign(icon) }, onClick = onClick)

/** One of the menu's four most used: its sign over its name. */
@Composable
private fun Quick(icon: ImageVector, text: String, modifier: Modifier, on: Boolean = false, onClick: () -> Unit) {
    val c = Ddm.colors
    Column(
        modifier.clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 4.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(48.dp).clip(CircleShape).background(if (on) c.accent else c.accentSoft), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = if (on) c.onAccent else c.accent, modifier = Modifier.size(24.dp))
        }
        Spacer(Modifier.height(6.dp))
        Text(text, style = MaterialTheme.typography.labelSmall, color = c.text, textAlign = TextAlign.Center, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
}

/** The letters' size on this site, a step at a time; the page behind follows at once. */
@Composable
private fun TextSizeRow(now: Int, onSet: (Int) -> Unit) {
    val sizes = BrowserSettings.TEXT_SIZES
    val smaller = sizes.lastOrNull { it < now }
    val larger = sizes.firstOrNull { it > now }
    val fmt = rememberFormats()
    val percent = remember(now, fmt) { fmt.percent(now.toLong(), 100) }
    OneRow(
        title = stringResource(R.string.browser_text_size), leading = { Sign(Icons.Rounded.FormatSize) },
        trailing = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ActionIcon(Icons.Rounded.Remove, stringResource(R.string.browser_text_smaller), enabled = smaller != null, tint = Ddm.colors.accent) { smaller?.let(onSet) }
                Text(
                    percent, style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(min = 48.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
                ActionIcon(Icons.Rounded.Add, stringResource(R.string.browser_text_larger), enabled = larger != null, tint = Ddm.colors.accent) { larger?.let(onSet) }
            }
        },
    )
}

/** Find in page: takes the top bar's place while it is open. */
@Composable
fun FindBar(finding: Finding, isPrivate: Boolean, onWords: (String) -> Unit, onNext: (forward: Boolean) -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val ink = if (isPrivate) c.onSky else c.text
    val quiet = if (isPrivate) c.onSkySecondary else c.textSecondary
    val focus = remember { FocusRequester() }
    val keyboard = LocalFocusManager.current
    val hint = stringResource(R.string.browser_find_hint)
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    Row(modifier.fillMaxWidth().background(if (isPrivate) c.sky else c.page).height(TopBarHeight).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).clip(CircleShape).background(if (isPrivate) c.onSky.copy(alpha = 0.10f) else c.card).heightIn(min = 46.dp).padding(horizontal = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f)) {
                if (finding.words.isEmpty()) Text(hint, style = MaterialTheme.typography.bodyLarge, color = quiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                BasicTextField(
                    value = finding.words, onValueChange = onWords, singleLine = true, textStyle = MaterialTheme.typography.bodyLarge.copy(color = ink),
                    cursorBrush = SolidColor(c.accent), keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = {
                        keyboard.clearFocus()
                        onNext(true)
                    }),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = hint }.testTag("browser-find-field"),
                )
            }
            if (finding.words.isNotEmpty()) {
                val none = finding.of == 0
                Text(
                    if (none) stringResource(if (finding.done) R.string.browser_find_none else R.string.browser_looking) else stringResource(R.string.browser_find_of, numeral(finding.at + 1), numeral(finding.of)),
                    style = Ddm.figures, color = if (none && finding.done) c.bad else quiet, maxLines = 1,
                    modifier = Modifier.padding(start = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        BarIcon(Icons.Rounded.KeyboardArrowUp, stringResource(R.string.browser_find_before), ink, enabled = finding.of > 0, width = 44.dp) { onNext(false) }
        BarIcon(Icons.Rounded.KeyboardArrowDown, stringResource(R.string.browser_find_next), ink, enabled = finding.of > 0, width = 44.dp) { onNext(true) }
        BarIcon(Icons.Rounded.Close, stringResource(R.string.browser_find_close), ink, width = 44.dp, onClick = onClose)
    }
}
