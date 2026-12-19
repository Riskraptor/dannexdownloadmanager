@file:androidx.annotation.OptIn(markerClass = [androidx.media3.common.util.UnstableApi::class])

package ke.co.kavangi.dannex.player

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AspectRatio
import androidx.compose.material.icons.rounded.ScreenLockRotation
import androidx.compose.material.icons.rounded.ScreenRotation
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.media3.common.PlaybackException
import androidx.media3.ui.AspectRatioFrameLayout
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.naming.MediaKinds

/** How the picture fills the screen, and how subtitles look: the player's own choices. */
object Look {
    /** Fit (all of it), fill (cropped to the screen), stretch. */
    val FITS = listOf(AspectRatioFrameLayout.RESIZE_MODE_FIT, AspectRatioFrameLayout.RESIZE_MODE_ZOOM, AspectRatioFrameLayout.RESIZE_MODE_FILL)
    val FIT_NAMES = listOf(R.string.player_fit, R.string.player_crop, R.string.player_stretch)

    /** Subtitles' size as a fraction of the picture's height: small, normal, large. */
    val SUB_SIZES = listOf(0.045f, 0.0533f, 0.07f)
    val SUB_SIZE_NAMES = listOf(R.string.player_sub_small, R.string.player_sub_normal, R.string.player_sub_large)

    /** Their distance from the bottom: low, higher (clear of a phone's own bars and hands). */
    val SUB_POSITIONS = listOf(0.08f, 0.2f)
    val SUB_POSITION_NAMES = listOf(R.string.player_sub_low, R.string.player_sub_higher)
}

/** What went wrong, for what the player says and offers. */
enum class PlayProblem { NONE, NETWORK, FORMAT, OTHER }

fun problemOf(e: PlaybackException?): PlayProblem = when {
    e == null -> PlayProblem.NONE
    e.errorCode in setOf(
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
        PlaybackException.ERROR_CODE_TIMEOUT,
    ) -> PlayProblem.NETWORK
    e.errorCode in 3000..3999 || e.errorCode in 4000..4999 -> PlayProblem.FORMAT
    else -> PlayProblem.OTHER
}

/** What the player waits for, said over the picture with the comet going round; NONE: nothing. */
internal enum class Wait { NONE, STARTING, MORE, AGAIN }

/** How often a dropped line is tried again (every three seconds) before the player says that it can't. */
internal const val AGAIN_TRIES = 40

/**
 * What the player waits for: [playing] is the file asked for and [ready] the last one that could
 * be played (their addresses), so the next episode's start isn't taken for the last one's. A
 * dropped line reads the same through all its tries ([retries]), not one word between two others.
 */
internal fun waitOf(playing: String?, ready: String?, buffering: Boolean, error: Boolean, problem: PlayProblem, retries: Int): Wait = when {
    error -> if (problem == PlayProblem.NETWORK && retries < AGAIN_TRIES) Wait.AGAIN else Wait.NONE
    retries > 0 && buffering -> Wait.AGAIN
    playing != null && ready != playing -> Wait.STARTING
    buffering -> Wait.MORE
    else -> Wait.NONE
}

/** The file in another app that plays it (the phone's own player, VLC…), chosen by the person. */
fun openElsewhere(context: Context, uri: Uri, name: String) {
    val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, MediaKinds.mimeOf(name)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    val chooser = Intent.createChooser(view, context.getString(R.string.action_open_with))
        .putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(android.content.ComponentName(context, PlayerActivity::class.java)))
    runCatching { context.startActivity(chooser) }
}

/**
 * The small buttons beside the clock: the picture's size, and rotation. Rotation shows whether
 * the player holds a turn ([held]: a locked screen, tapped to turn with the phone again).
 */
@Composable
fun PlayerTools(fit: Int, onFit: () -> Unit, held: Boolean, onRotate: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onFit, modifier = Modifier.clip(CircleShape)) {
            Icon(Icons.Rounded.AspectRatio, contentDescription = stringResource(R.string.player_aspect) + ": " + stringResource(Look.FIT_NAMES[fit]), tint = Color.White)
        }
        IconButton(onClick = onRotate, modifier = Modifier.clip(CircleShape)) {
            Icon(
                if (held) Icons.Rounded.ScreenLockRotation else Icons.Rounded.ScreenRotation,
                contentDescription = stringResource(if (held) R.string.player_rotate_follow else R.string.player_rotate),
                tint = Color.White,
            )
        }
    }
}

/** A pill of words over the picture (what a gesture did, what the player waits for). */
@Composable
fun Pill(text: String, modifier: Modifier = Modifier) {
    androidx.compose.material3.Text(
        text,
        color = Color.White,
        style = androidx.compose.material3.MaterialTheme.typography.bodyLarge,
        modifier = modifier.clip(CircleShape).background(Color(0xB3000000)).padding(horizontal = 22.dp, vertical = 12.dp),
    )
}
