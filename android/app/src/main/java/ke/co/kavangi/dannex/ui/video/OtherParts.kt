package ke.co.kavangi.dannex.ui.video

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Bone
import ke.co.kavangi.dannex.ui.oneui.CometProgress
import ke.co.kavangi.dannex.ui.oneui.CometScene
import ke.co.kavangi.dannex.ui.oneui.Flow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SkeletonFile
import ke.co.kavangi.dannex.ui.oneui.SkeletonLine
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.Waiting
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.Tools
import ke.co.kavangi.dannex.video.Why

/** Back to the list this was opened from. */
@Composable
internal fun BackLine(chooser: VideoChooser) {
    if (!chooser.canGoBack) return
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) { BackButton { chooser.goBack() } }
}

/** The page is looked at: the shape of what comes; the first time on this phone, what it takes is made ready. */
@Composable
internal fun ColumnScope.LookingPart(chooser: VideoChooser, unpacking: Float?, computers: List<ComputerState>, away: Away) = Scrolling {
    BackLine(chooser)
    if (unpacking != null) {
        Told(Scene.PHONE, text(R.string.video_preparing), text(R.string.video_preparing_text), waiting = true)
        CometProgress(unpacking.coerceIn(0f, 1f), Flow.RUNNING, height = 8.dp, modifier = Modifier.padding(horizontal = 32.dp, vertical = 14.dp))
    } else {
        Text(
            stringResource(R.string.video_looking, ltr(chooser.site)), style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.padding(horizontal = 24.dp).semantics { liveRegion = LiveRegionMode.Polite },
        )
        Spacer(Modifier.height(12.dp))
        Waiting(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
            Bone(Modifier.align(Alignment.CenterHorizontally).widthIn(max = 360.dp).fillMaxWidth().aspectRatio(16f / 9f), RoundedCornerShape(20.dp))
            Spacer(Modifier.height(14.dp))
            SkeletonLine(0.86f, height = 14.dp)
            Spacer(Modifier.height(9.dp))
            SkeletonLine(0.42f)
            Spacer(Modifier.height(8.dp))
            repeat(2) { SkeletonFile(index = it) }
        }
    }
    // Rather there than here: said at once, without waiting for the look to end.
    if (computers.isNotEmpty()) Instead(computers.take(1), away, Modifier.padding(horizontal = 20.dp, vertical = 12.dp))
}

/** Nothing to save, and why; what can be done about it. */
@Composable
internal fun ColumnScope.FailedPart(chooser: VideoChooser, f: Show.Failed, computers: List<ComputerState>, away: Away) = Scrolling {
    val (title, meaning) = words(f.why)
    BackLine(chooser)
    Told(Scene.SEARCH, stringResource(title), stringResource(meaning))
    // The site's own words, where ours don't say it all.
    f.words?.takeIf { f.why == Why.OTHER || f.why == Why.GONE || f.why == Why.SIGN_IN }?.let {
        Text(
            stringResource(R.string.video_site_says, it), style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 6.dp),
        )
    }
    Spacer(Modifier.height(14.dp))
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (f.why == Why.SIGN_IN && chooser.canSignIn) {
            PillButton(stringResource(R.string.video_use_sign_in, ltr(chooser.site)), Modifier.fillMaxWidth().testTag("video-sign-in")) { chooser.withSignIn() }
            Text(stringResource(R.string.video_use_sign_in_text), style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 12.dp))
        } else if (f.why != Why.PROTECTED && f.why != Why.NONE) {
            PillButton(text(R.string.action_try_again), Modifier.fillMaxWidth().testTag("video-again"), icon = Icons.Rounded.Refresh) { chooser.start() }
        }
        if (computerHelps(f.why)) Instead(computers.take(3), away)
    }
}

/** This phone can't read pages itself: why, and where it can be done. */
@Composable
internal fun ColumnScope.UnablePart(u: Show.Unable, computers: List<ComputerState>, away: Away) = Scrolling {
    val why = text(if (u.able == Tools.Able.OLD_ANDROID) R.string.video_unable_old else R.string.video_unable_build)
    Told(Scene.COMPUTER, text(R.string.video_unable), if (computers.isEmpty()) why + " " + text(R.string.video_unable_pair) else why)
    Spacer(Modifier.height(14.dp))
    Instead(computers.take(3), away, Modifier.padding(horizontal = 20.dp))
}

/** Added: how many, with a spark. */
@Composable
internal fun ColumnScope.SavedPart(s: Show.Saved) = Scrolling {
    val title = if (s.count > 0) pluralStringResource(R.plurals.video_added, s.count, s.count) else text(R.string.sent_phone_existing)
    Told(Scene.DONE, title, if (s.count > 0 && s.there > 0) pluralStringResource(R.plurals.video_there, s.there, s.there) else "")
    Spacer(Modifier.height(18.dp))
}

/** A scene, what it is about, and what it means. */
@Composable
internal fun Told(scene: Scene, title: String, meaning: String, waiting: Boolean = false) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 8.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        CometScene(scene, size = 132.dp, waiting = waiting)
        Text(title, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
        if (meaning.isNotEmpty()) Text(meaning, style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary, textAlign = TextAlign.Center)
    }
}

/** "Try with Studio PC": the page's address goes to a paired computer, which looks at it itself. */
@Composable
internal fun Instead(computers: List<ComputerState>, away: Away, modifier: Modifier = Modifier) {
    Column(Modifier.fillMaxWidth().then(modifier), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        computers.forEach { s ->
            SoftButton(stringResource(R.string.video_try_computer, s.computer.name), Modifier.fillMaxWidth().testTag("video-computer"), enabled = !away.busy, icon = Icons.Rounded.Computer) { away.send(s.id, null) }
        }
    }
}

@Composable
internal fun Again(onClick: () -> Unit) {
    Spacer(Modifier.height(12.dp))
    SoftButton(text(R.string.action_try_again), Modifier.padding(horizontal = 20.dp), onClick = onClick)
}
