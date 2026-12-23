package ke.co.kavangi.dannex.ui

import android.os.Environment
import android.os.StatFs
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.NavItem
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush

/** How wide the window is (Material's window size classes): the layout follows it. */
enum class Width { COMPACT, MEDIUM, EXPANDED }

@Composable
fun windowWidth(): Width {
    val w = LocalConfiguration.current.screenWidthDp
    return when {
        w >= 840 -> Width.EXPANDED
        w >= 600 -> Width.MEDIUM
        else -> Width.COMPACT
    }
}

/**
 * Set by a tab while it shows its own bar of actions at the bottom (a selection): the tab bar
 * steps aside meanwhile, so the two are never drawn one over the other.
 */
val LocalTabBarHidden = compositionLocalOf<androidx.compose.runtime.MutableState<Boolean>?> { null }

/** Opens the side panel (phones), for the menu button in each tab's bar; null where it stays open. */
val LocalOpenPanel = compositionLocalOf<(() -> Unit)?> { null }

@Composable
fun ProvidePanel(open: (() -> Unit)?, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalOpenPanel provides open, content = content)

/**
 * One UI's side panel. On phones (opened from the top left) it holds only what the tab bar
 * doesn't: the queues, Settings, sending files, pairing, About, and the phone's free space. On tablets,
 * unfolded phones and in landscape there is no tab bar: it stays open and holds the app's main
 * places too, and Add a download (the tab bar's round button on phones).
 */
@Composable
fun SidePanel(
    items: List<NavItem>,
    selected: Int,
    onTab: (Int) -> Unit,
    openSettings: () -> Unit,
    openPair: () -> Unit,
    openSend: () -> Unit,
    openAbout: () -> Unit,
    openQueues: () -> Unit,
    onAdd: () -> Unit,
    /** The tab bar is shown (phones): the main places aren't repeated here. */
    withTabBar: Boolean,
    modifier: Modifier = Modifier,
) {
    val g = rememberGraph()
    val c = Ddm.colors
    val fmt = rememberFormats()
    val computers by g.computers.list.collectAsStateWithLifecycle()
    val (free, total) = remember(computers.size) {
        runCatching { StatFs(Environment.getExternalStorageDirectory().path).let { it.availableBytes to it.totalBytes } }.getOrDefault(0L to 0L)
    }
    Column(
        modifier.fillMaxHeight().width(if (withTabBar) 300.dp else 264.dp).background(if (withTabBar) androidx.compose.ui.graphics.Color.Transparent else c.page).windowInsetsPadding(WindowInsets.safeDrawing)
            .verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        // DDM's name on a band of its night sky, the Comet beside it.
        Row(
            Modifier.fillMaxWidth().padding(vertical = 8.dp).clip(RoundedCornerShape(22.dp))
                .background(c.skyBrush())
                .padding(horizontal = 14.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(42.dp))
            Spacer(Modifier.width(12.dp))
            Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineSmall, color = c.onSky, maxLines = 2)
        }
        if (!withTabBar) {
            PanelRow(Icons.Rounded.Add, stringResource(R.string.action_add_download), false, onAdd)
            Spacer(Modifier.height(6.dp))
            items.forEachIndexed { i, item -> PanelRow(if (i == selected) item.selectedIcon else item.icon, item.label, i == selected, onClick = { onTab(i) }) }
            Spacer(Modifier.height(10.dp))
        }
        PanelRow(Icons.Rounded.Schedule, stringResource(R.string.queues_title), false, openQueues)
        PanelRow(Icons.Rounded.Settings, stringResource(R.string.settings_title), false, openSettings)
        if (computers.isNotEmpty()) PanelRow(Icons.Rounded.UploadFile, stringResource(R.string.action_send_files), false, openSend)
        PanelRow(Icons.Rounded.QrCodeScanner, stringResource(R.string.action_pair_another), false, openPair)
        PanelRow(Icons.Rounded.Info, stringResource(R.string.about_title), false, openAbout)
        if (total > 0) {
            Header(stringResource(R.string.panel_storage))
            Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
                Progress((total - free).toFloat() / total)
                Spacer(Modifier.height(6.dp))
                Text(stringResource(R.string.panel_storage_free, fmt.size(free), fmt.size(total)), style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun Header(text: String) = Text(
    text,
    style = MaterialTheme.typography.labelMedium,
    color = Ddm.colors.textSecondary,
    modifier = Modifier.padding(start = 16.dp, top = 18.dp, bottom = 6.dp),
)

@Composable
private fun PanelRow(
    icon: ImageVector,
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    dot: androidx.compose.ui.graphics.Color? = null,
    summary: String? = null,
) {
    val c = Ddm.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp))
            .background(if (selected) c.accentSoft else androidx.compose.ui.graphics.Color.Transparent)
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box {
            Icon(icon, contentDescription = null, tint = if (selected) c.accent else c.text)
            if (dot != null) Box(Modifier.align(Alignment.BottomEnd).size(9.dp).clip(CircleShape).background(dot))
        }
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.titleSmall, color = if (selected) c.accent else c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (summary != null) Text(summary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
