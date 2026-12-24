package ke.co.kavangi.dannex.ui.share

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.HideImage
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.PostLooks
import ke.co.kavangi.dannex.remote.PostReason
import ke.co.kavangi.dannex.share.PostTexts
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.theme.Ddm

/**
 * A post sent to a computer, in the share sheet: its DDM looking for each photo and video in it
 * (the sheet may be closed, a notification then says the end), what it found (the sheet closes by
 * itself), or why there is nothing to save, with Try again and Open post. A torrent once the
 * computer has read it, the same way.
 */
@Composable
fun PostResult(f: PostLooks.Followed, onRetry: () -> Unit, onOpen: (() -> Unit)?) {
    val c = Ddm.colors
    val res = LocalResources.current
    // Looking, nothing found yet (what is found first shows at once, the rest coming).
    if (!f.ended && !PostTexts.found(f.answer)) {
        ShareBusy(stringResource(R.string.post_looking, f.name))
        Text(
            stringResource(R.string.post_looking_hint),
            style = MaterialTheme.typography.bodySmall,
            color = c.textSecondary,
            modifier = Modifier.padding(horizontal = 22.dp),
        )
        return
    }
    val found = PostTexts.found(f.answer)
    val why = PostTexts.reason(res, f)
    val (icon, tint) = when {
        found -> Icons.Rounded.CheckCircle to c.good
        f.answer.reason == PostReason.SIGN_IN -> Icons.Rounded.Lock to c.warn
        f.answer.reason == PostReason.REMOVED -> Icons.Rounded.LinkOff to c.warn
        f.answer.reason == PostReason.EXISTS -> Icons.Rounded.Folder to c.warn
        PostTexts.nothing(f.answer) -> Icons.Rounded.HideImage to c.warn
        else -> Icons.Rounded.ErrorOutline to c.bad
    }
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).clip(RoundedCornerShape(22.dp)).background(c.card).padding(18.dp)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }
            .testTag("post-result"),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Icon(
                icon, contentDescription = null, tint = tint,
                modifier = Modifier.size(30.dp).then(if (found) Modifier.spark(true, tint) else Modifier),
            )
            Column(Modifier.weight(1f)) {
                Text(PostTexts.headline(res, f), style = MaterialTheme.typography.bodyLarge)
                Text(
                    PostTexts.name(f), style = MaterialTheme.typography.bodySmall, color = c.textSecondary,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (why != null) {
            Text(why, style = MaterialTheme.typography.bodyMedium, color = c.textSecondary, modifier = Modifier.padding(start = 44.dp))
        }
    }
    if (PostTexts.again(f)) {
        Row(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            PillButton(
                stringResource(R.string.action_try_again), Modifier.weight(1f).testTag("post-retry"),
                icon = Icons.Rounded.Refresh, onClick = onRetry,
            )
            if (onOpen != null) {
                SoftButton(
                    stringResource(R.string.action_open_post), Modifier.weight(1f).testTag("post-open"),
                    icon = Icons.AutoMirrored.Rounded.OpenInNew, onClick = onOpen,
                )
            }
        }
    }
}
