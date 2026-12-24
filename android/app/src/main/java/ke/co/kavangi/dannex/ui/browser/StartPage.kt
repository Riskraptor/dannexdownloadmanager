package ke.co.kavangi.dannex.ui.browser

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.BookmarkEntity
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.Privates
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.browser.TopSite
import ke.co.kavangi.dannex.browser.TopSites
import ke.co.kavangi.dannex.ui.LocalTabBarHidden
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import java.util.concurrent.TimeUnit

/** A tile of the start page: a site, its name under its icon. */
@Immutable
data class Tile(val url: String, val title: String, val host: String, val icon: Bitmap? = null, val folder: Boolean = false)

/** A page of the last time, to go on with. */
@Immutable
data class Before(val id: Long, val title: String, val host: String, val picture: Bitmap? = null)

/** What the start page shows. */
@Immutable
data class StartLook(
    val bookmarks: List<Tile> = emptyList(),
    val moreBookmarks: Boolean = false,
    val top: List<Tile> = emptyList(),
    val before: List<Before> = emptyList(),
    val week: Int = 0,
    val shield: Shield.State = Shield.State.UP,
    val shieldOn: Boolean = true,
    val tabs: Int = 1,
    val isPrivate: Boolean = false,
    /** Private tabs keep their sign-ins apart on this phone. */
    val apart: Boolean = true,
    /** Everything above has been read: an empty page is really empty. */
    val read: Boolean = true,
)

@Immutable
class StartDeeds(
    val address: () -> Unit = {},
    val open: (String) -> Unit = {},
    val hold: (Tile) -> Unit = {},
    val resume: (Long) -> Unit = {},
    val bookmarks: () -> Unit = {},
    val shield: () -> Unit = {},
    val tabs: () -> Unit = {},
    val newTab: () -> Unit = {},
    val menu: () -> Unit = {},
)

@Composable
internal fun StartPage(b: Browser, t: Tab, deeds: StartDeeds) {
    val kept by remember(b) { b.db.bookmarks().observe() }.collectAsStateWithLifecycle(null)
    val week by remember(b) { b.week() }.collectAsStateWithLifecycle(0)
    val shield by b.shield.state.collectAsStateWithLifecycle()
    val s by b.settings.flow.collectAsStateWithLifecycle()
    val top by produceState<List<TopSite>?>(null, kept, t) {
        val now = System.currentTimeMillis()
        val marks = kept?.mapNotNull { Address.host(it.url) }?.toSet() ?: return@produceState
        value = TopSites.of(b.db.history().pages(now - TimeUnit.DAYS.toMillis(60), 400), now, 8, without = marks)
    }
    val before = b.before.filter { !it.isStart && it !== t }.take(8)
    for (p in before) LaunchedEffect(p.id) { b.pictures.load(p) }
    val look = StartLook(
        bookmarks = kept.orEmpty().filter { it.parent == 0L }.sortedBy { it.isFolder }.take(8).map { m -> m.tile(b) },
        moreBookmarks = kept.orEmpty().size > 8 || kept.orEmpty().any { it.parent != 0L },
        top = top.orEmpty().map { Tile(it.url, it.title, it.host, b.iconOf(it.host)) },
        before = before.map { Before(it.id, it.title.ifBlank { Address.shown(it.url) }, Address.shown(it.url), it.picture) },
        week = week, shield = shield, shieldOn = s.shield, tabs = b.tabs.count { it.isPrivate == t.isPrivate }, isPrivate = t.isPrivate, apart = Privates.apart,
        read = kept != null && top != null && b.ready,
    )
    StartContent(look, deeds)
}

@Composable
private fun BookmarkEntity.tile(b: Browser): Tile {
    val host = Address.host(url)
    return Tile(url.orEmpty(), title, host ?: title, b.iconOf(host), isFolder)
}

@Composable
fun StartContent(look: StartLook, deeds: StartDeeds) {
    val c = Ddm.colors
    LargeTitleScreen(
        title = stringResource(if (look.isPrivate) R.string.browser_private_title else R.string.tab_browser),
        bottomSpace = if (LocalTabBarHidden.current != null) FloatingBarSpace else 16.dp,
        actions = {
            TabsButton(look.tabs, c.text, deeds.tabs, deeds.newTab)
            ActionIcon(Icons.Rounded.MoreVert, stringResource(R.string.browser_menu), tint = c.text, onClick = deeds.menu)
        },
    ) {
        item(key = "address", contentType = "address") { StartAddress(look.isPrivate, deeds.address) }
        if (look.isPrivate) {
            item(key = "private", contentType = "band") { PrivateBand(look.apart) }
        }
        if (look.bookmarks.isNotEmpty()) {
            item(key = "bookmarks-h", contentType = "header") {
                SectionHeader(
                    stringResource(R.string.browser_bookmarks),
                    trailing = if (look.moreBookmarks) {
                        { More(stringResource(R.string.action_see_all), deeds.bookmarks) }
                    } else {
                        null
                    },
                )
            }
            item(key = "bookmarks", contentType = "tiles") { Tiles(look.bookmarks, deeds) }
        }
        if (!look.isPrivate) {
            if (look.before.isNotEmpty()) {
                item(key = "before-h", contentType = "header") { SectionHeader(stringResource(R.string.browser_continue)) }
                item(key = "before", contentType = "row") { Continue(look.before, deeds.resume) }
            }
            if (look.top.isNotEmpty()) {
                item(key = "top-h", contentType = "header") { SectionHeader(stringResource(R.string.browser_most_used)) }
                item(key = "top", contentType = "tiles") { Tiles(look.top, deeds) }
            }
            if (look.read && look.bookmarks.isEmpty() && look.before.isEmpty() && look.top.isEmpty()) {
                item(key = "empty", contentType = "empty") {
                    EmptyState(stringResource(R.string.browser_start_title), stringResource(R.string.browser_start_text), scene = Scene.SEARCH)
                }
            }
            item(key = "shield", contentType = "band") { ShieldBand(look, deeds.shield) }
        }
    }
}

@Composable
private fun More(text: String, onClick: () -> Unit) {
    Box(Modifier.heightIn(min = 48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 10.dp), contentAlignment = Alignment.Center) {
        Text(text, style = MaterialTheme.typography.labelMedium, color = Ddm.colors.accent)
    }
}

/** The field as it stands on the start page: tapped, it opens for typing. */
@Composable
private fun StartAddress(isPrivate: Boolean, onClick: () -> Unit) {
    val c = Ddm.colors
    Row(
        Readable.padding(horizontal = 12.dp, vertical = 8.dp)
            .heightIn(min = 58.dp)
            .clip(CircleShape)
            .then(if (isPrivate) Modifier.background(c.skyBrush()) else Modifier.background(c.card))
            .border(if (isPrivate) 0.7.dp else 1.4.dp, if (isPrivate) c.onSky.copy(alpha = 0.12f) else c.accent.copy(alpha = 0.35f), CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .testTag("browser-start-address")
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = if (isPrivate) c.onSky else c.accent, modifier = Modifier.size(24.dp))
        Spacer(Modifier.width(14.dp))
        Text(
            stringResource(R.string.browser_address_hint), style = MaterialTheme.typography.bodyLarge, color = if (isPrivate) c.onSkySecondary else c.textSecondary,
            maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Sites as tiles, four in a row. */
@Composable
private fun Tiles(tiles: List<Tile>, deeds: StartDeeds) {
    Card {
        Column(Modifier.padding(horizontal = 8.dp, vertical = 10.dp)) {
            for (row in tiles.chunked(4)) {
                Row(Modifier.fillMaxWidth()) {
                    for (tile in row) SiteTile(tile, Modifier.weight(1f), deeds)
                    repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun SiteTile(tile: Tile, modifier: Modifier, deeds: StartDeeds) {
    val open = { if (tile.folder) deeds.bookmarks() else deeds.open(tile.url) }
    Column(
        modifier
            .clip(RoundedCornerShape(18.dp))
            .combinedClickable(
                role = Role.Button, onLongClickLabel = stringResource(R.string.action_more),
                onLongClick = if (tile.folder) null else ({ deeds.hold(tile) }), onClick = open,
            )
            .padding(horizontal = 4.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (tile.folder) FolderIcon(50.dp) else SiteIcon(tile.host, tile.icon, 50.dp)
        Spacer(Modifier.height(8.dp))
        Text(
            tile.title.ifBlank { tile.host }, style = MaterialTheme.typography.labelSmall, color = Ddm.colors.text, textAlign = TextAlign.Center,
            maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun Continue(pages: List<Before>, onOpen: (Long) -> Unit) {
    val c = Ddm.colors
    LazyRow(
        Readable.padding(vertical = 6.dp),
        contentPadding = PaddingValues(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(pages, key = { it.id }) { p ->
            Column(
                Modifier
                    .width(164.dp)
                    .clip(CardShape)
                    .background(c.card)
                    .then(if (c.dark) Modifier else Modifier.border(0.7.dp, c.divider, CardShape))
                    .clickable(role = Role.Button) { onOpen(p.id) },
            ) {
                PagePicture(p.picture, p.host, Modifier.fillMaxWidth().aspectRatio(1.55f))
                Column(Modifier.padding(horizontal = 14.dp, vertical = 10.dp)) {
                    Text(p.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(ltr(p.host), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

/** A page as it looked when it was left; its site's letter on quiet ground when no picture was kept. */
@Composable
internal fun PagePicture(picture: Bitmap?, host: String, modifier: Modifier, icon: Bitmap? = null, start: Boolean = false) {
    val c = Ddm.colors
    Box(modifier.background(if (c.dark) c.raised else c.page), contentAlignment = Alignment.Center) {
        if (picture != null) {
            Image(picture.asImageBitmap(), contentDescription = null, modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = Alignment.TopCenter)
        } else if (start) {
            HomeIcon(44.dp)
        } else {
            SiteIcon(host, icon, 44.dp)
        }
    }
}

/** What the shield did this week, on the night band. */
@Composable
private fun ShieldBand(look: StartLook, onClick: () -> Unit) {
    val c = Ddm.colors
    val fmt = rememberFormats()
    val says = when {
        look.shield == Shield.State.ABSENT -> stringResource(R.string.browser_shield_absent)
        !look.shieldOn -> stringResource(R.string.browser_shield_off_everywhere)
        look.shield == Shield.State.FETCHING || look.shield == Shield.State.EMPTY -> stringResource(R.string.browser_shield_fetching)
        look.shield == Shield.State.FAILED -> stringResource(R.string.browser_shield_failed)
        look.week == 0 -> stringResource(R.string.browser_shield_week_none)
        else -> null
    }
    Row(
        Readable.padding(start = 12.dp, end = 12.dp, top = 18.dp, bottom = 6.dp)
            .clip(CardShape)
            .background(c.skyBrush())
            .border(0.7.dp, c.onSky.copy(alpha = 0.08f), CardShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 20.dp, vertical = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Shield, contentDescription = null, tint = if (says == null) c.amber else c.onSkySecondary, modifier = Modifier.size(30.dp))
        Spacer(Modifier.width(16.dp))
        if (says == null) {
            Text(fmt.count(look.week.toLong()), style = MaterialTheme.typography.headlineLarge, color = c.head, maxLines = 1)
            Spacer(Modifier.width(14.dp))
            Text(pluralStringResource(R.plurals.browser_week, look.week), style = MaterialTheme.typography.bodyMedium, color = c.onSky, modifier = Modifier.weight(1f))
        } else {
            Text(says, style = MaterialTheme.typography.bodyMedium, color = c.onSky, modifier = Modifier.weight(1f))
        }
    }
}

/** What a private tab keeps to itself, and what it doesn't. */
@Composable
private fun PrivateBand(apart: Boolean) {
    val c = Ddm.colors
    Column(
        Readable.padding(horizontal = 12.dp, vertical = 8.dp).clip(CardShape).background(c.skyBrush()).padding(horizontal = 20.dp, vertical = 20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.VisibilityOff, contentDescription = null, tint = c.amber, modifier = Modifier.size(26.dp))
            Spacer(Modifier.width(14.dp))
            Text(stringResource(R.string.browser_private_keeps), style = MaterialTheme.typography.titleMedium, color = c.onSky)
        }
        Text(
            stringResource(if (apart) R.string.browser_private_apart else R.string.browser_private_shared), style = MaterialTheme.typography.bodyMedium,
            color = if (apart) c.onSky else c.head,
        )
        Text(stringResource(R.string.browser_private_not), style = MaterialTheme.typography.bodyMedium, color = c.onSkySecondary)
    }
}

/** A folder of bookmarks, as large as a site's icon. */
@Composable
internal fun FolderIcon(size: Dp = 40.dp) {
    val c = Ddm.colors
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.3f)).background(c.accentSoft), contentAlignment = Alignment.Center) {
        Icon(Icons.Rounded.Folder, contentDescription = null, tint = c.accent, modifier = Modifier.size(size * 0.5f))
    }
}
