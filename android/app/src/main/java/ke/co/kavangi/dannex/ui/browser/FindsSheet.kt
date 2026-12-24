package ke.co.kavangi.dannex.ui.browser

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.HighQuality
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.Find
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.browser.listPictures
import ke.co.kavangi.dannex.browser.lookAt
import ke.co.kavangi.dannex.browser.listed
import ke.co.kavangi.dannex.browser.pageIsVideo
import ke.co.kavangi.dannex.browser.pending
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.PageMedia.Kind

/** The sheet's groups, each for the kinds it shows; pictures are looked for only when asked. */
enum class Group(val label: Int, val kinds: Set<Kind>) {
    ALL(R.string.browser_group_all, Kind.entries.toSet()),
    VIDEOS(R.string.browser_group_videos, setOf(Kind.VIDEO, Kind.STREAM)),
    SOUNDS(R.string.browser_group_sounds, setOf(Kind.AUDIO)),
    SUBTITLES(R.string.browser_group_subtitles, setOf(Kind.SUBTITLES)),
    FILES(R.string.browser_group_files, setOf(Kind.FILE)),
    PICTURES(R.string.browser_group_pictures, setOf(Kind.IMAGE)),
}

/**
 * What the page at [t] holds. [onSave]: the ticked ones, saved; [onOne]: one with its own choices
 * (name, folder, a stream's quality); [onVideo]: the page itself as a video's, its qualities.
 */
@Composable
internal fun FindsSheet(b: Browser, t: Tab, first: Group = Group.ALL, tickAll: Boolean = false, onSave: (List<Find>) -> Unit, onOne: (Find) -> Unit, onVideo: () -> Unit, onDismiss: () -> Unit) {
    // Their sizes and lengths are asked for while the list is looked at, what comes later too.
    LaunchedEffect(t, t.url, t.finds.size) { b.lookAt(t) }
    var pictures by remember { mutableStateOf(first == Group.PICTURES) }
    LaunchedEffect(pictures) { if (pictures) b.listPictures(t) }
    Sheet(onDismiss) {
        FindsContent(
            host = t.host.orEmpty(), finds = t.finds, first = first, tickAll = tickAll, locked = t.locked,
            video = VideoPages.isVideoPage(t.url), pieces = t.pieces, loading = t.loading,
            picture = { f ->
                val at = f.poster ?: f.url.takeIf { f.kind == Kind.IMAGE }
                val p by produceState(at?.let { b.thumbs.now(it) }, at) { if (at != null && value == null) value = b.thumbs.of(at, b.pending(t, at)) }
                p
            },
            onPictures = { pictures = true }, onSave = onSave, onOne = onOne, onVideo = onVideo,
        )
    }
}

@Composable
fun FindsContent(
    host: String,
    finds: List<Find>,
    first: Group = Group.ALL,
    /** Every one of [first] is ticked, also those that come in a moment later (until the person ticks one). */
    tickAll: Boolean = false,
    locked: Boolean = false,
    video: Boolean = false,
    pieces: Boolean = false,
    loading: Boolean = false,
    picture: @Composable (Find) -> Bitmap? = { null },
    ticked: Set<String>? = null,
    onPictures: () -> Unit = {},
    onSave: (List<Find>) -> Unit = {},
    onOne: (Find) -> Unit = {},
    onVideo: () -> Unit = {},
) {
    val c = Ddm.colors
    var group by remember { mutableStateOf(first) }
    val can = finds.filter { !it.locked }
    // The one thing the page plays is ticked already: the button is one tap away.
    var ticks by remember { mutableStateOf(ticked ?: can.singleOrNull { it.playing }?.let { setOf(it.key) }.orEmpty()) }
    var touched by remember { mutableStateOf(false) }
    if (tickAll && !touched) ticks = can.filter { it.kind in first.kinds }.map { it.key }.toSet()
    val shown = finds.filter { it.kind in group.kinds }
    val chosen = can.filter { it.key in ticks }
    val listed = finds.listed(group.kinds, band = group == Group.ALL && finds.pageIsVideo(video, pieces))
    // All there is here is protected.
    val shut = can.isEmpty() && (locked || finds.isNotEmpty())

    Column(Modifier.padding(horizontal = 24.dp, vertical = 6.dp)) {
        Text(
            when {
                listed > 0 -> pluralStringResource(R.plurals.browser_found, listed, numeral(listed))
                shut -> stringResource(R.string.browser_found_locked)
                else -> stringResource(R.string.browser_found_title)
            },
            style = MaterialTheme.typography.headlineSmall, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        Text(ltr(host), style = MaterialTheme.typography.bodyMedium, color = c.textSecondary)
    }
    if (finds.pageIsVideo(video, pieces)) VideoBand(video, onVideo)
    if (locked || shut) Note(Icons.Rounded.Lock, stringResource(R.string.browser_locked), c.warn)
    val groups = Group.entries.filter { g -> g == Group.PICTURES || g == Group.ALL || finds.any { it.kind in g.kinds } }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (g in groups) {
            FilterChip(stringResource(g.label), g == group) {
                group = g
                if (g == Group.PICTURES) onPictures()
            }
        }
    }
    if (shown.isEmpty()) {
        // What is protected won't show however long the person waits; pictures may.
        if (!shut || group == Group.PICTURES) EmptyState(
            title = stringResource(if (group == Group.PICTURES) R.string.browser_no_pictures else if (loading) R.string.browser_looking else R.string.browser_nothing_title),
            text = stringResource(if (group == Group.PICTURES) R.string.browser_no_pictures_text else R.string.browser_nothing_text),
            scene = if (group == Group.PICTURES) Scene.SEARCH else Scene.PLAY, waiting = loading,
        )
    } else {
        val free = shown.filter { !it.locked }
        if (free.size > 1) {
            val all = free.all { it.key in ticks }
            val state = if (all) ToggleableState.On else if (free.any { it.key in ticks }) ToggleableState.Indeterminate else ToggleableState.Off
            OneRow(
                title = stringResource(R.string.browser_select_all), titleMaxLines = 1,
                modifier = Modifier.semantics {
                    role = Role.Checkbox
                    toggleableState = state
                },
                leading = { Tick(state) },
                onClick = {
                    touched = true
                    ticks = if (all) ticks - free.map { it.key }.toSet() else ticks + free.map { it.key }
                },
            )
            Divider()
        }
        for (f in shown.take(MOST)) {
            FindRow(f, f.key in ticks, picture(f), onTick = {
                touched = true
                ticks = if (f.key in ticks) ticks - f.key else ticks + f.key
            }, onOne = { onOne(f) })
        }
        if (shown.size > MOST) {
            Text(
                pluralStringResource(R.plurals.browser_more_finds, shown.size - MOST, numeral(shown.size - MOST)), style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
            )
        }
        Spacer(Modifier.height(12.dp))
        PillButton(
            if (chosen.isEmpty()) stringResource(R.string.browser_save_none) else pluralStringResource(R.plurals.browser_save_n, chosen.size, numeral(chosen.size)),
            Modifier.fillMaxWidth().padding(horizontal = 20.dp).testTag("browser-save-ticked"), enabled = chosen.isNotEmpty(),
        ) { onSave(chosen) }
    }
    Spacer(Modifier.height(18.dp))
}

/** The page is a video's own: its qualities are looked up from its address. */
@Composable
private fun VideoBand(known: Boolean, onClick: () -> Unit) {
    val c = Ddm.colors
    Box(Modifier.padding(horizontal = 12.dp, vertical = 6.dp).clip(RoundedCornerShape(22.dp)).background(c.accentSoft)) {
        OneRow(
            title = stringResource(if (known) R.string.browser_video_page else R.string.browser_video_pieces),
            summary = stringResource(if (known) R.string.browser_video_page_text else R.string.browser_video_pieces_text),
            leading = { Icon(Icons.Rounded.HighQuality, contentDescription = null, tint = c.accent, modifier = Modifier.size(28.dp)) },
            trailing = { Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = c.accent) },
            modifier = Modifier.testTag("browser-video-page"), onClick = onClick,
        )
    }
}

@Composable
internal fun Note(icon: androidx.compose.ui.graphics.vector.ImageVector, text: String, tint: Color) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(12.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium)
    }
}

/** All, some or none of them chosen, as large and as round as the signs under it. */
@Composable
private fun Tick(state: ToggleableState) {
    val c = Ddm.colors
    val shape = RoundedCornerShape(15.dp)
    Box(
        Modifier.size(46.dp).clip(shape).then(if (state == ToggleableState.Off) Modifier.border(1.6.dp, c.textSecondary, shape) else Modifier.background(c.accent)),
        contentAlignment = Alignment.Center,
    ) {
        val sign = if (state == ToggleableState.On) Icons.Rounded.Check else Icons.Rounded.Remove
        if (state != ToggleableState.Off) Icon(sign, contentDescription = null, tint = c.onAccent, modifier = Modifier.size(25.dp))
    }
}

@Composable
private fun FindRow(f: Find, on: Boolean, picture: Bitmap?, onTick: () -> Unit, onOne: () -> Unit) {
    val c = Ddm.colors
    OneRow(
        title = f.name, summary = factsOf(f), enabled = !f.locked,
        modifier = Modifier.testTag("browser-find").semantics {
            role = Role.Checkbox
            toggleableState = if (on) ToggleableState.On else ToggleableState.Off
        },
        leading = {
            Box(Modifier.size(46.dp)) {
                if (picture != null && !on) {
                    Image(
                        picture.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize().clip(RoundedCornerShape(15.dp)).background(c.track),
                    )
                } else {
                    KindIcon(f.name, selected = on)
                }
            }
        },
        trailing = if (f.locked) {
            { Icon(Icons.Rounded.Lock, contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(20.dp)) }
        } else {
            { ActionIcon(Icons.Rounded.Tune, stringResource(R.string.browser_save_one, f.name), tint = c.accent, onClick = onOne) }
        },
        onClick = if (f.locked) null else onTick,
    )
}

/**
 * [facts] in a line that breaks before a fact, never after the dot between two or within a short one,
 * each one piece read in its own direction (a size's number stays beside its unit in Arabic);
 * [next], what comes after choosing it, on a line of its own.
 */
internal fun factLine(facts: List<String>, next: String? = null): String =
    listOfNotNull(facts.joinToString(" ·\u00A0") { piece(if (it.length > 12) it else it.replace(' ', '\u00A0')) }.ifEmpty { null }, next).joinToString("\n")

/**
 * [text] as one piece: a left-to-right one ("40.0 KB", "from films.example") set apart in one
 * left-to-right isolate, its own inner marks dropped; a right-to-left one ("148 ميغابايت") left in
 * the line's own direction, which is right to left wherever such a size is written. The line keeps
 * two levels of direction: Android drew a third one (a right-to-left isolate in a right-to-left
 * line, or an isolate inside another) in the wrong order, the number on the wrong side of its unit.
 */
private fun piece(text: String): String {
    val rtl = text.any { Character.getDirectionality(it).let { d -> d == Character.DIRECTIONALITY_RIGHT_TO_LEFT || d == Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC } }
    return if (rtl) text else "\u2066" + text.filterNot { it in '\u2066'..'\u2069' } + "\u2069"
}

/** What is known of a find, in the order a person asks it: its quality, its length, its size. */
@Composable
private fun factsOf(f: Find): String {
    val fmt = rememberFormats()
    if (f.locked) return stringResource(R.string.browser_find_locked)
    val facts = listOfNotNull(
        if (f.live) stringResource(R.string.browser_find_live) else null,
        f.height?.let { ltr("${it}p") },
        f.seconds?.takeIf { it > 0 && !f.live }?.let { ltr(fmt.clock(it * 1000L)) },
        f.size.takeIf { it > 0 }?.let { fmt.size(it) },
    )
    return factLine(facts, if (f.kind == Kind.STREAM) stringResource(R.string.browser_find_stream) else null).ifEmpty { if (f.looked) Address.host(f.url)?.let(::ltr).orEmpty() else stringResource(R.string.browser_find_asking) }
}

private const val MOST = 120
