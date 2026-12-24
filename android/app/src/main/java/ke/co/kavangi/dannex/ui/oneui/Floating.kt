package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import ke.co.kavangi.dannex.ui.theme.Ddm

data class NavItem(val label: String, val icon: ImageVector, val selectedIcon: ImageVector, val tag: String)

/** The height the floating bar takes over the content (content scrolls under it). */
val FloatingBarSpace = 96.dp

/** With the main action floating above the bar. */
val FloatingBarActionSpace = 174.dp

/**
 * The floating tab bar: a capsule of night sky low on the screen (in both themes, DDM's mark on
 * every tab), each tab its icon over its name, the chosen one lit by the comet (an amber pill,
 * cream words); above it at the end, a round button for the screen's main action.
 */
@Composable
fun FloatingNav(
    items: List<NavItem>,
    selected: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    action: (@Composable () -> Unit)? = null,
) {
    val c = Ddm.colors
    BoxWithConstraints(modifier.fillMaxWidth()) {
    // The tabs, centred, the same width on every tab (nothing moves under the thumb); on the
    // narrowest phones (under 52 dp a tab) icons only, their names read out instead.
    val barWidth = minOf(maxWidth - 32.dp, 420.dp)
    val labels = (barWidth - 8.dp) / items.size >= 52.dp
    Column(
        Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // The screen's main action floats above the bar, at the end (where the thumb is).
        Box(Modifier.fillMaxWidth().height(if (action != null) 78.dp else 0.dp).padding(end = 20.dp), contentAlignment = Alignment.TopEnd) {
            androidx.compose.animation.AnimatedVisibility(
                visible = action != null,
                enter = androidx.compose.animation.scaleIn() + androidx.compose.animation.fadeIn(),
                exit = androidx.compose.animation.scaleOut() + androidx.compose.animation.fadeOut(),
            ) {
                // The last action shown stays drawn while it leaves.
                val last = remember { mutableListOf<@Composable () -> Unit>() }
                if (action != null) {
                    last.clear()
                    last += action
                }
                last.firstOrNull()?.invoke()
            }
        }
        Row(
            Modifier
                .width(barWidth)
                .shadow(16.dp, CircleShape, ambientColor = c.sky, spotColor = c.sky)
                .clip(CircleShape)
                .background(c.navBar)
                .border(0.7.dp, c.onSky.copy(alpha = 0.10f), CircleShape)
                .padding(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items.forEachIndexed { i, item ->
                val on = i == selected
                val bg by animateColorAsState(if (on) c.onSky.copy(alpha = 0.13f) else Color.Transparent, label = "tab")
                val fg by animateColorAsState(if (on) c.head else c.onSkySecondary, label = "tab-text")
                Column(
                    Modifier
                        .weight(1f)
                        .clip(CircleShape)
                        .background(bg)
                        .selectable(selected = on, role = Role.Tab) { onSelect(i) }
                        .testTag(item.tag)
                        .heightIn(min = 54.dp)
                        .padding(horizontal = 2.dp, vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Icon(
                        if (on) item.selectedIcon else item.icon,
                        contentDescription = if (labels) null else item.label,
                        tint = if (on) c.amber else fg,
                        modifier = Modifier.size(24.dp),
                    )
                    if (labels) {
                        Text(
                            item.label,
                            style = MaterialTheme.typography.labelSmall,
                            color = fg,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
    }
}

/** The round action button above the tab bar: the comet's head, ink on it, a warm glow under it. */
@Composable
fun FloatingAction(icon: ImageVector, label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.92f else 1f, label = "fab")
    Box(
        modifier
            .scale(scale)
            .size(64.dp)
            .shadow(14.dp, CircleShape, ambientColor = c.ember, spotColor = c.amber)
            .clip(CircleShape)
            .background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(c.head, c.action)))
            .clickable(interactionSource = source, indication = null, role = Role.Button, onClickLabel = label, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = label, tint = c.onAction, modifier = Modifier.size(30.dp))
    }
}

/** One action of the floating action bar (icon over name), for a selection or an item. */
data class BarAction(val label: String, val icon: ImageVector, val enabled: Boolean = true, val onClick: () -> Unit)

/** One UI's floating bar of actions at the bottom (App info's Open, Force stop…). */
@Composable
fun ActionCapsule(actions: List<BarAction>, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    Row(
        modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = 10.dp),
        horizontalArrangement = Arrangement.Center,
    ) {
        Row(
            Modifier
                .widthIn(max = 520.dp)
                .shadow(16.dp, CircleShape, ambientColor = c.sky, spotColor = c.sky)
                .clip(CircleShape)
                .background(c.navBar)
                .border(0.7.dp, c.onSky.copy(alpha = 0.10f), CircleShape)
                .padding(horizontal = 8.dp, vertical = 6.dp),
        ) {
            actions.forEach { a ->
                Column(
                    Modifier
                        .clip(CircleShape)
                        .clickable(enabled = a.enabled, role = Role.Button, onClick = a.onClick)
                        .heightIn(min = 54.dp)
                        .widthIn(min = 76.dp)
                        .padding(horizontal = 10.dp, vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    val tint = if (a.enabled) c.onSky else c.onSkySecondary.copy(alpha = 0.5f)
                    Icon(a.icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
                    Text(a.label, style = MaterialTheme.typography.labelSmall, color = tint, maxLines = 1)
                }
            }
        }
    }
}

/** A dialog button: text, split evenly with the others, as One UI's dialogs end. */
data class DialogButton(val label: String, val destructive: Boolean = false, val onClick: () -> Unit)

/**
 * One UI's dialog: low on the screen (where the thumb is), rounded, its title, its words or
 * content, its buttons side by side.
 */
@Composable
fun OneDialog(
    onDismiss: () -> Unit,
    title: String? = null,
    text: String? = null,
    buttons: List<DialogButton> = emptyList(),
    content: (@Composable ColumnScope.() -> Unit)? = null,
) {
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(
            Modifier.fillMaxSize().clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onDismiss)
                .windowInsetsPadding(WindowInsets.navigationBars),
            contentAlignment = Alignment.BottomCenter,
        ) {
            DialogCard(title, text, buttons, content)
        }
    }
}

/** A dialog's card itself (its title, words, content and buttons), drawn where it is placed. */
@Composable
fun DialogCard(
    title: String? = null,
    text: String? = null,
    buttons: List<DialogButton> = emptyList(),
    content: (@Composable ColumnScope.() -> Unit)? = null,
) {
    val c = Ddm.colors
    Column(
        Modifier
            .padding(12.dp)
            .widthIn(max = 560.dp)
            .fillMaxWidth()
            .clip(RoundedCornerShape(28.dp))
            .background(c.raised)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
            .padding(top = 24.dp, bottom = 8.dp),
    ) {
        if (title != null) {
            Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(horizontal = 24.dp))
            Spacer(Modifier.height(10.dp))
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 24.dp)) {
            if (text != null) Text(text, style = MaterialTheme.typography.bodyLarge, color = c.textSecondary)
            content?.invoke(this)
        }
        if (buttons.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                buttons.forEachIndexed { i, b ->
                    if (i > 0) Box(Modifier.width(0.7.dp).height(20.dp).background(c.divider))
                    Text(
                        b.label,
                        style = MaterialTheme.typography.labelLarge,
                        color = if (b.destructive) c.bad else c.accent,
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .weight(1f)
                            .clip(CircleShape)
                            .clickable(role = Role.Button, onClick = b.onClick)
                            .heightIn(min = 48.dp)
                            .padding(vertical = 14.dp),
                    )
                }
            }
        }
    }
}

/**
 * A sheet from the bottom, rounded as One UI's, with its drag handle. [scrolls]: as a whole; one
 * whose own parts scroll (a long list over a button that stays) says no.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(onDismiss: () -> Unit, scrolls: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = state,
        containerColor = Ddm.colors.raised,
        shape = RoundedCornerShape(topStart = 30.dp, topEnd = 30.dp),
        // The navigation bar and the keyboard kept clear: the sheet's buttons stay above them;
        // a sheet taller than the screen scrolls.
        contentWindowInsets = { WindowInsets.navigationBars.union(WindowInsets.ime) },
    ) {
        Column(
            Modifier.fillMaxWidth().then(if (scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier).padding(bottom = 12.dp),
            content = content,
        )
    }
}
