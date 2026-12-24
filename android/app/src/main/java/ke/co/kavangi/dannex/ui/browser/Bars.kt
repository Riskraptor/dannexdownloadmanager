package ke.co.kavangi.dannex.ui.browser

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.GppMaybe
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.LockOpen
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.RemoveModerator
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Lock
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.theme.Ddm

/** The bar over a page (under the phone's status bar), and the capsule below it. */
internal val TopBarHeight = 56.dp
internal val BottomBarHeight = 62.dp
internal val BottomBarGap = 10.dp

/** What the bars say of the page that shows. */
@Immutable
data class BarLook(
    /** The site's host, or the words searched for. */
    val shown: String,
    val lock: Lock = Lock.SECURE,
    val loading: Boolean = false,
    val progress: Int = 0,
    val isPrivate: Boolean = false,
    val back: Boolean = false,
    val forward: Boolean = false,
    /** What the page holds that a person would save. */
    val finds: Int = 0,
    val tabs: Int = 1,
    /** Ads and trackers stopped on this page; null: the shield is down here. */
    val stopped: Int? = 0,
)

/** What the bars' buttons do. */
@Immutable
class BarDeeds(
    val address: () -> Unit = {},
    val site: () -> Unit = {},
    val shield: () -> Unit = {},
    val reload: () -> Unit = {},
    val stop: () -> Unit = {},
    val back: () -> Unit = {},
    val forward: () -> Unit = {},
    val finds: () -> Unit = {},
    val tabs: () -> Unit = {},
    val newTab: () -> Unit = {},
    val menu: () -> Unit = {},
)

/** Over a page: how safe it is, where it is, the shield's count, and loading it again. */
@Composable
internal fun TopBar(look: BarLook, deeds: BarDeeds, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().background(barGround(look.isPrivate)).height(TopBarHeight)) {
        AddressPill(look, deeds, Modifier.padding(horizontal = 10.dp).align(Alignment.Center))
        PageProgress(look, Modifier.align(Alignment.BottomCenter))
    }
}

/** Landscape and wide windows: the same in one slim bar, the page gets the rest. */
@Composable
internal fun SlimBar(look: BarLook, deeds: BarDeeds, modifier: Modifier = Modifier) {
    val ink = if (look.isPrivate) Ddm.colors.onSky else Ddm.colors.text
    Box(modifier.fillMaxWidth().background(barGround(look.isPrivate)).height(TopBarHeight)) {
        Row(Modifier.fillMaxWidth().align(Alignment.Center).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            BarIcon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.action_back), ink, onClick = deeds.back)
            BarIcon(Icons.AutoMirrored.Rounded.ArrowForward, stringResource(R.string.browser_forward), ink, enabled = look.forward, onClick = deeds.forward)
            AddressPill(look, deeds, Modifier.weight(1f).padding(horizontal = 4.dp))
            CometButton(look.finds, deeds.finds, Modifier.padding(horizontal = 4.dp), size = 46.dp)
            TabsButton(look.tabs, ink, deeds.tabs, deeds.newTab)
            BarIcon(Icons.Rounded.MoreVert, stringResource(R.string.browser_menu), ink, tag = "browser-menu", onClick = deeds.menu)
        }
        PageProgress(look, Modifier.align(Alignment.BottomCenter))
    }
}

/** A private tab's bars are night in both themes: seen at a glance, with no word needed. */
@Composable
private fun barGround(isPrivate: Boolean): Color = if (isPrivate) Ddm.colors.sky else Ddm.colors.page

@Composable
private fun PageProgress(look: BarLook, modifier: Modifier) {
    val alpha by animateFloatAsState(if (look.loading) 1f else 0f, label = "page-progress")
    if (alpha > 0f) {
        CometProgress(
            look.progress / 100f, Flow.RUNNING,
            modifier.fillMaxWidth().clearAndSetSemantics {}.graphicsAlpha(alpha), height = 3.dp, track = Color.Transparent,
        )
    }
}

@Composable
private fun AddressPill(look: BarLook, deeds: BarDeeds, modifier: Modifier) {
    val c = Ddm.colors
    val ink = if (look.isPrivate) c.onSky else c.text
    val quiet = if (look.isPrivate) c.onSkySecondary else c.textSecondary
    Row(
        modifier
            .widthIn(max = 720.dp)
            .fillMaxWidth()
            .height(48.dp)
            .clip(CircleShape)
            .background(if (look.isPrivate) c.onSky.copy(alpha = 0.10f) else c.card)
            .then(if (c.dark || look.isPrivate) Modifier else Modifier.border(0.7.dp, c.divider, CircleShape)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BarIcon(
            when (look.lock) {
                Lock.SECURE -> Icons.Rounded.Lock
                Lock.OPEN -> Icons.Rounded.LockOpen
                Lock.BROKEN -> Icons.Rounded.GppMaybe
            },
            stringResource(
                when (look.lock) {
                    Lock.SECURE -> R.string.browser_lock_secure
                    Lock.OPEN -> R.string.browser_lock_open
                    Lock.BROKEN -> R.string.browser_lock_broken
                },
            ),
            when (look.lock) {
                Lock.SECURE -> quiet
                Lock.OPEN -> if (look.isPrivate) c.amber else c.warn
                Lock.BROKEN -> c.bad
            },
            iconSize = 18.dp, width = 44.dp, tag = "browser-lock", onClick = deeds.site,
        )
        Box(
            Modifier
                .weight(1f)
                .heightIn(min = 48.dp)
                .clickable(role = Role.Button, onClickLabel = stringResource(R.string.browser_edit_address), onClick = deeds.address)
                .testTag("browser-address"),
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(ltr(look.shown), style = MaterialTheme.typography.titleSmall, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        ShieldButton(look.stopped, ink, quiet, deeds.shield)
        if (look.loading) {
            BarIcon(Icons.Rounded.Close, stringResource(R.string.browser_stop), ink, iconSize = 20.dp, width = 44.dp, onClick = deeds.stop)
        } else {
            BarIcon(Icons.Rounded.Refresh, stringResource(R.string.browser_reload), ink, iconSize = 20.dp, width = 44.dp, onClick = deeds.reload)
        }
    }
}

/** The shield with what it stopped on this page; crossed out where it is down. */
@Composable
private fun ShieldButton(stopped: Int?, ink: Color, quiet: Color, onClick: () -> Unit) {
    val name = stringResource(R.string.browser_shield)
    val state = when {
        stopped == null -> stringResource(R.string.browser_shield_down)
        stopped == 0 -> stringResource(R.string.browser_shield_up)
        else -> pluralStringResource(R.plurals.browser_stopped, stopped, numeral(stopped))
    }
    Row(
        Modifier
            .heightIn(min = 48.dp)
            .widthIn(min = 44.dp)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) {
                contentDescription = name
                stateDescription = state
            }
            .padding(horizontal = 8.dp)
            .testTag("browser-shield"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Icon(
            if (stopped == null) Icons.Rounded.RemoveModerator else Icons.Rounded.Shield, contentDescription = null,
            tint = if (stopped == null) quiet else ink, modifier = Modifier.size(19.dp),
        )
        if (stopped != null && stopped > 0) {
            Spacer(Modifier.width(4.dp))
            Text(few(stopped), style = Ddm.figures.copy(fontWeight = FontWeight.SemiBold), color = ink, modifier = Modifier.clearAndSetSemantics {})
        }
    }
}

/** A count as a small button has room for it. */
internal fun few(n: Int): String = if (n > 99) "99+" else n.toString()

/**
 * Below a page, in the place of the app's own bar and in its look: back, forward, what the page
 * holds (the comet), the tabs, the menu.
 */
@Composable
internal fun BottomBar(look: BarLook, deeds: BarDeeds, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    BoxWithConstraints(modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = BottomBarGap), contentAlignment = Alignment.BottomCenter) {
        Row(
            Modifier
                .width(minOf(maxWidth - 32.dp, 420.dp))
                .height(BottomBarHeight)
                .shadow(16.dp, CircleShape, ambientColor = c.sky, spotColor = c.sky)
                .clip(CircleShape)
                .background(c.navBar)
                .border(0.7.dp, c.onSky.copy(alpha = 0.10f), CircleShape)
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Slot { BarIcon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.action_back), c.onSky, tag = "browser-back", onClick = deeds.back) }
            Slot { BarIcon(Icons.AutoMirrored.Rounded.ArrowForward, stringResource(R.string.browser_forward), c.onSky, enabled = look.forward, onClick = deeds.forward) }
            Spacer(Modifier.width(72.dp))
            Slot { TabsButton(look.tabs, c.onSky, deeds.tabs, deeds.newTab) }
            Slot { BarIcon(Icons.Rounded.MoreVert, stringResource(R.string.browser_menu), c.onSky, tag = "browser-menu", onClick = deeds.menu) }
        }
        CometButton(look.finds, deeds.finds, Modifier.offset(y = (-8).dp))
    }
}

@Composable
private fun RowScope.Slot(content: @Composable () -> Unit) = Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { content() }

/**
 * What the page holds, under the thumb: amber with its count as soon as there is something to
 * save (a spark says when), quiet while there isn't.
 */
@Composable
internal fun CometButton(count: Int, onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 62.dp) {
    val c = Ddm.colors
    val some = count > 0
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.92f else 1f, label = "comet-press")
    val top by animateColorAsState(if (some) c.head else c.skyHigh, label = "comet-top")
    val low by animateColorAsState(if (some) c.action else c.sky, label = "comet-low")
    val ink by animateColorAsState(if (some) c.onAction else c.onSkySecondary, label = "comet-ink")
    val name = if (some) pluralStringResource(R.plurals.browser_found, count, numeral(count)) else stringResource(R.string.browser_found_none)
    Box(modifier, contentAlignment = Alignment.Center) {
        Box(
            Modifier
                .spark(some)
                .scale(scale)
                .size(size)
                .shadow(if (some) 14.dp else 4.dp, CircleShape, ambientColor = c.ember, spotColor = if (some) c.amber else c.sky)
                .clip(CircleShape)
                .background(Brush.verticalGradient(listOf(top, low)))
                .border(0.7.dp, c.onSky.copy(alpha = if (some) 0f else 0.14f), CircleShape)
                .clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick)
                .semantics { contentDescription = name }
                .testTag("browser-comet"),
            contentAlignment = Alignment.Center,
        ) { CometMark(ink, size * 0.46f) }
        if (some) {
            // The count, on the night behind it: read against the amber and against any page.
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = 5.dp, y = (-3).dp)
                    .heightIn(min = 22.dp)
                    .widthIn(min = 22.dp)
                    .clip(CircleShape)
                    .background(c.sky)
                    .border(1.4.dp, c.amber, CircleShape)
                    .padding(horizontal = 6.dp, vertical = 2.dp)
                    .clearAndSetSemantics {},
                contentAlignment = Alignment.Center,
            ) { Text(few(count), style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold), color = c.head, maxLines = 1) }
        }
    }
}

/** A comet coming down: its head low at the start, its tail three strokes up to the other side. */
@Composable
internal fun CometMark(ink: Color, size: Dp) {
    Canvas(Modifier.size(size)) {
        val s = this.size.minDimension
        val head = Offset(s * 0.32f, s * 0.68f)
        fun stroke(from: Offset, to: Offset, width: Float, strength: Float) = drawLine(
            Brush.linearGradient(listOf(ink, ink.copy(alpha = strength)), start = from, end = to), from, to, strokeWidth = s * width, cap = StrokeCap.Round,
        )
        stroke(Offset(s * 0.42f, s * 0.58f), Offset(s * 0.94f, s * 0.06f), 0.11f, 0.25f)
        stroke(Offset(s * 0.28f, s * 0.42f), Offset(s * 0.56f, s * 0.14f), 0.085f, 0.2f)
        stroke(Offset(s * 0.58f, s * 0.72f), Offset(s * 0.86f, s * 0.44f), 0.085f, 0.2f)
        drawCircle(ink, radius = s * 0.23f, center = head)
    }
}

/** How many tabs are open, in the square that stands for them; held down: a new tab. */
@Composable
internal fun TabsButton(count: Int, ink: Color, onClick: () -> Unit, onLongClick: () -> Unit) {
    val name = pluralStringResource(R.plurals.browser_tabs, count, numeral(count))
    val fresh = stringResource(R.string.browser_new_tab)
    Box(
        Modifier
            .size(48.dp)
            .clip(CircleShape)
            .combinedClickable(role = Role.Button, onLongClickLabel = fresh, onLongClick = onLongClick, onClick = onClick)
            .semantics { contentDescription = name }
            .testTag("browser-tabs"),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.heightIn(min = 23.dp).widthIn(min = 23.dp).border(1.8.dp, ink, RoundedCornerShape(7.dp)).padding(horizontal = 4.dp).clearAndSetSemantics {},
            contentAlignment = Alignment.Center,
        ) { Text(few(count), style = MaterialTheme.typography.labelSmall.copy(fontWeight = FontWeight.Bold), color = ink, maxLines = 1) }
    }
}

@Composable
internal fun BarIcon(
    icon: ImageVector,
    label: String,
    tint: Color,
    enabled: Boolean = true,
    iconSize: Dp = 23.dp,
    width: Dp = 48.dp,
    tag: String? = null,
    onClick: () -> Unit,
) {
    Box(
        Modifier
            .width(width)
            .height(48.dp)
            .clip(CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .then(if (tag != null) Modifier.testTag(tag) else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = label, tint = if (enabled) tint else tint.copy(alpha = 0.35f), modifier = Modifier.size(iconSize))
    }
}
