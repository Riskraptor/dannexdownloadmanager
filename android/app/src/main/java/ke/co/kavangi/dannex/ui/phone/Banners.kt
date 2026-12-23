package ke.co.kavangi.dannex.ui.phone

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.view.textclassifier.TextClassifier
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.BatteryAlert
import androidx.compose.material.icons.rounded.BatteryChargingFull
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.FolderOff
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.SelfUpdate
import ke.co.kavangi.dannex.core.Stopped
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.naming.ClipCatch
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.neverShrink
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What the Phone tab says above the list: each with what happened and the next step. */
class Banners(
    val offline: Boolean,
    val lostFolders: List<String>,
    val askBattery: Boolean,
    val stopped: Stopped?,
    val clipLink: String?,
    val update: SelfUpdate.State,
    val onBatteryAllow: () -> Unit,
    val onBatteryLater: () -> Unit,
    val onStoppedHow: () -> Unit,
    val onStoppedLater: () -> Unit,
    val onClipDismiss: () -> Unit,
    val onUpdate: () -> Unit,
    val openWifi: () -> Unit,
)

/** The link last offered from the clipboard, so the same one isn't offered again. */
private object ClipMemory {
    var offered: String? = null

    /** The clipboard last looked at (its time, Android 8 and later) and the link found in it. */
    var stamp = 0L
    var found: String? = null
}

@Composable
fun rememberBanners(hasItems: Boolean, showHow: () -> Unit): Banners {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val net by g.network.state.collectAsStateWithLifecycle()
    val settings by g.settings.flow.collectAsStateWithLifecycle()
    val update by g.selfUpdate.state.collectAsStateWithLifecycle()
    val stopped by g.lastStop.stopped.collectAsStateWithLifecycle()
    var clip by remember { mutableStateOf<String?>(null) }
    var lost by remember { mutableStateOf(emptyList<String>()) }
    // Known before the first picture: a card that comes a moment later pushes the list down.
    var restricted by remember { mutableStateOf(SystemPages.batteryRestricted(context)) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val focused = LocalWindowInfo.current.isWindowFocused

    // Each time the app comes back: the folders and the battery choice again (the person may
    // have changed them in the meantime).
    LaunchedEffect(settings.folderUri, settings.receivedUri, settings.kindFolders) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // Asks the memory card: never on the screen's thread.
            lost = withContext(Dispatchers.IO) { g.storage.lostFolders(settings) }
            restricted = SystemPages.batteryRestricted(context)
        }
    }
    // The clipboard once the window has the focus (Android 10 and later give it only then).
    LaunchedEffect(focused, settings.clipboardCatch, settings.clipboardKinds) {
        clip = if (focused && settings.clipboardCatch) {
            clipboardLink(context)?.takeIf { it != ClipMemory.offered && ClipCatch.offers(settings, it) }
        } else {
            null
        }
    }

    return Banners(
        offline = !net.connected && hasItems,
        lostFolders = lost,
        // One card about the battery at a time: a stop's steps have Android's question among them.
        askBattery = hasItems && restricted && !settings.askedBattery && stopped == null,
        stopped = stopped,
        clipLink = clip,
        update = update,
        onBatteryAllow = {
            scope.launch { g.settings.setAskedBattery() }
            SystemPages.allowBackground(context)
        },
        onBatteryLater = { scope.launch { g.settings.setAskedBattery() } },
        // Said again soon if what was allowed wasn't enough; dismissed, not for a week.
        onStoppedHow = {
            g.lastStop.seen(days = 1)
            showHow()
        },
        onStoppedLater = { g.lastStop.seen(days = 7) },
        onClipDismiss = {
            ClipMemory.offered = clip
            clip = null
        },
        onUpdate = { g.selfUpdate.now() },
        openWifi = { SystemPages.wifi(context) },
    )
}

/**
 * A link on the clipboard, read only when it likely is one: Android 12 and later classify the
 * clipboard first (and show their "pasted" notice only when the app reads it).
 */
private fun clipboardLink(context: Context): String? {
    val cm = context.getSystemService(ClipboardManager::class.java) ?: return null
    val desc = cm.primaryClipDescription ?: return null
    if (!desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) && !desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_URILIST)) return null
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
        desc.classificationStatus == ClipDescription.CLASSIFICATION_COMPLETE &&
        desc.getConfidenceScore(TextClassifier.TYPE_URL) < 0.5f
    ) {
        return null
    }
    // The same clipboard as last time: not read again (Android 12 and later say each read).
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && desc.timestamp != 0L && desc.timestamp == ClipMemory.stamp) return ClipMemory.found
    val text = cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString() ?: return null
    val link = Links.pick(null, text, null)?.takeIf { ClipCatch.kindOf(it) != null }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) ClipMemory.stamp = desc.timestamp
    ClipMemory.found = link
    return link
}

/** A copied link worth offering under [s] (Settings → Clipboard and sharing; its defaults when not given). */
internal fun worthOffering(link: String, s: ke.co.kavangi.dannex.data.Settings = ke.co.kavangi.dannex.data.Settings()): Boolean =
    ClipCatch.offers(s, link)

/** The phone stopped DDM in the middle of its downloads: said once, with the way to prevent it. */
@Composable
internal fun StoppedCard(stop: Stopped, onLater: () -> Unit, onHow: () -> Unit, modifier: Modifier = Modifier) {
    Card(modifier) {
        OneRow(
            title = pluralStringResource(R.plurals.stopped_title, stop.count, stop.count),
            summary = pluralStringResource(R.plurals.stopped_text, stop.count),
            leading = { IconBadge(Icons.Rounded.BatteryAlert, Ddm.colors.warn) },
            titleMaxLines = 4,
            gap = 4.dp,
        )
        CardButtons(stringResource(R.string.action_not_now), onLater, stringResource(R.string.stopped_how), onHow)
    }
}

/** A card's two buttons, under its text: the [quiet] one first, both as tall as the taller. */
@Composable
internal fun CardButtons(
    quiet: String,
    onQuiet: () -> Unit,
    action: String,
    onAction: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
) {
    Row(
        modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 14.dp).height(IntrinsicSize.Max),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
    ) {
        SoftButton(quiet, Modifier.fillMaxHeight(), onClick = onQuiet)
        PillButton(action, Modifier.fillMaxHeight(), icon = icon, onClick = onAction)
    }
}

/** The banners as list items, above the downloads: they come and go softly, the rows sliding. */
fun LazyListScope.phoneBanners(b: Banners, onAdd: () -> Unit, openSettings: () -> Unit) {
    val u = b.update
    if (u !is SelfUpdate.State.Idle) {
        item(key = "update") {
            // Found, getting, ready: one height (getting has no second line).
            Card(Modifier.animateItem().neverShrink("update")) {
                OneRow(
                    title = when (u) {
                        is SelfUpdate.State.Found -> stringResource(R.string.update_available, u.update.version)
                        is SelfUpdate.State.Getting -> stringResource(R.string.update_getting, u.update.version)
                        is SelfUpdate.State.Ready -> stringResource(R.string.update_ready, u.update.version)
                        SelfUpdate.State.Idle -> ""
                    },
                    summary = when (u) {
                        is SelfUpdate.State.Found -> stringResource(R.string.update_download)
                        is SelfUpdate.State.Ready -> stringResource(R.string.update_ready_text)
                        else -> null
                    },
                    leading = { IconBadge(Icons.Rounded.SystemUpdate, Ddm.colors.accent) },
                    onClick = if (u is SelfUpdate.State.Getting) null else b.onUpdate,
                )
            }
        }
    }
    b.stopped?.let { stop ->
        item(key = "stopped") { StoppedCard(stop, b.onStoppedLater, b.onStoppedHow, Modifier.animateItem()) }
    }
    if (b.offline) {
        item(key = "offline") {
            Card(Modifier.animateItem()) {
                OneRow(
                    title = stringResource(R.string.offline_title),
                    summary = stringResource(R.string.offline_text),
                    leading = { IconBadge(Icons.Rounded.CloudOff, Ddm.colors.warn) },
                    trailing = { SoftButton(stringResource(R.string.action_wifi), onClick = b.openWifi) },
                )
            }
        }
    }
    b.lostFolders.forEach { label ->
        item(key = "lost-$label") {
            Card(Modifier.animateItem()) {
                OneRow(
                    title = stringResource(R.string.folder_lost_title, label),
                    summary = stringResource(R.string.folder_lost_text),
                    leading = { IconBadge(Icons.Rounded.FolderOff, Ddm.colors.bad) },
                    trailing = { SoftButton(stringResource(R.string.folder_pick), onClick = openSettings) },
                )
            }
        }
    }
    b.clipLink?.let { link ->
        item(key = "clip") {
            Card(Modifier.animateItem()) {
                OneRow(
                    title = stringResource(R.string.clip_offer_title),
                    summary = ltr(link),
                    leading = { IconBadge(Icons.Rounded.ContentPaste, Ddm.colors.accent) },
                    titleMaxLines = 2,
                )
                CardButtons(
                    stringResource(R.string.action_not_now),
                    b.onClipDismiss,
                    stringResource(R.string.action_download),
                    onAction = {
                        b.onClipDismiss()
                        onAdd()
                    },
                )
            }
        }
    }
    if (b.askBattery) {
        item(key = "battery") {
            Card(Modifier.animateItem()) {
                OneRow(
                    title = stringResource(R.string.battery_title),
                    summary = stringResource(R.string.battery_text),
                    leading = { IconBadge(Icons.Rounded.BatteryChargingFull, Ddm.colors.good) },
                )
                CardButtons(stringResource(R.string.action_not_now), b.onBatteryLater, stringResource(R.string.action_allow), b.onBatteryAllow)
            }
        }
    }
}
