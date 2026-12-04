package ke.co.kavangi.dannex.ui.share

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.theme.Ddm

/** One thing shared or found: a file, a link, a post's photo or video. */
data class ShareItem(val key: String, val title: String, val detail: String?, val kindName: String, val torrent: Boolean = false)

/**
 * What came, as a list: one item as a card (its kind, its name, its address), several as rows
 * with a tick each (all ticked at first): the files another app shared, or, when a computer
 * reports several media in a post, each of them, so the person keeps the ones they want.
 */
@Composable
fun ShareItems(items: List<ShareItem>, ticked: Set<String>, onTick: (String, Boolean) -> Unit, title: String? = null) {
    val c = Ddm.colors
    val shape = RoundedCornerShape(20.dp)
    Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
        if (title != null && items.size > 1) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = c.textSecondary, modifier = Modifier.padding(start = 10.dp, bottom = 6.dp))
        }
        Column(
            Modifier.fillMaxWidth().clip(shape).background(c.card).then(if (c.dark) Modifier else Modifier.border(0.7.dp, c.divider, shape)),
        ) {
            items.forEach { item ->
                val on = item.key in ticked
                Row(
                    Modifier
                        .fillMaxWidth()
                        .then(if (items.size > 1) Modifier.toggleable(on, role = Role.Checkbox) { onTick(item.key, it) } else Modifier)
                        .heightIn(min = 56.dp)
                        .padding(start = 12.dp, end = 6.dp, top = 8.dp, bottom = 8.dp)
                        .testTag("share-item-${item.key}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    KindIcon(item.kindName, torrent = item.torrent, size = 40.dp)
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(item.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (!item.detail.isNullOrEmpty()) {
                            Text(item.detail, style = MaterialTheme.typography.bodySmall, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    if (items.size > 1) {
                        Checkbox(
                            checked = on,
                            onCheckedChange = null,
                            colors = CheckboxDefaults.colors(checkedColor = c.accent, checkmarkColor = c.onAccent),
                        )
                    }
                }
            }
        }
    }
}

/** A note under the targets: the computer chosen is away, it gets this when it's back. */
@Composable
fun AwayNote(name: String) {
    val c = Ddm.colors
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(Icons.Rounded.CloudOff, contentDescription = null, tint = c.warn, modifier = Modifier.size(18.dp))
        Text(stringResource(R.string.share_away_note, name), style = MaterialTheme.typography.bodySmall, color = c.text)
    }
}

/** A shared file's name and size, as its app tells them. */
fun describeShared(context: Context, uri: Uri): Pair<String, Long> {
    runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) return (c.getString(0) ?: uri.lastPathSegment ?: "file") to (if (c.isNull(1)) -1 else c.getLong(1))
        }
    }
    return (uri.lastPathSegment?.substringAfterLast('/') ?: "file") to -1L
}

/** A link's item: its title (or its last part) and its address. */
fun linkItem(link: String, title: String?, torrentName: String?): ShareItem {
    val last = runCatching { java.net.URI(link).path }.getOrNull().orEmpty().substringAfterLast('/')
    val name = title?.takeIf { it.isNotBlank() } ?: torrentName ?: last.ifEmpty { link }
    return ShareItem("link", name, ltr(link), last.ifEmpty { name }, torrent = torrentName != null || link.startsWith("magnet:"))
}
