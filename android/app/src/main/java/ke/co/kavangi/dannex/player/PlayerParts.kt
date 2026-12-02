package ke.co.kavangi.dannex.player

import androidx.annotation.OptIn
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.unit.dp
import androidx.media3.common.C
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.util.Locale

/**
 * The seek bar: what has played (DDM's blue), what is loaded, and for a torrent what has come
 * of the file, piece by piece; dragged or tapped, it seeks.
 */
@Composable
fun SeekBar(position: Long, duration: Long, buffered: Long, availability: FloatArray?, onSeek: (Long) -> Unit) {
    var dragging by remember { mutableStateOf(false) }
    var dragAt by remember { mutableFloatStateOf(0f) }
    val label = stringResource(R.string.player_seek)
    val fraction = if (dragging) dragAt else if (duration > 0) (position.toFloat() / duration).coerceIn(0f, 1f) else 0f
    Box(
        Modifier
            .fillMaxWidth()
            .height(36.dp)
            .semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f)
                setProgress { v ->
                    onSeek((v * duration).toLong())
                    true
                }
            }
            .pointerInput(duration) {
                detectTapGestures { o -> if (duration > 0) onSeek((o.x / size.width * duration).toLong().coerceIn(0, duration)) }
            }
            .pointerInput(duration) {
                detectHorizontalDragGestures(
                    onDragStart = { o ->
                        dragging = true
                        dragAt = (o.x / size.width).coerceIn(0f, 1f)
                    },
                    onDragEnd = {
                        dragging = false
                        if (duration > 0) onSeek((dragAt * duration).toLong())
                    },
                    onDragCancel = { dragging = false },
                    onHorizontalDrag = { change, dx ->
                        change.consume()
                        dragAt = (dragAt + dx / size.width).coerceIn(0f, 1f)
                    },
                )
            },
    ) {
        Canvas(Modifier.fillMaxWidth().height(36.dp)) {
            val h = if (dragging) 8.dp.toPx() else 5.dp.toPx()
            val y = size.height / 2 - h / 2
            val r = CornerRadius(h / 2, h / 2)
            drawRoundRect(Color(0x40FFFFFF), Offset(0f, y), Size(size.width, h), r)
            if (availability != null && availability.isNotEmpty()) {
                val w = size.width / availability.size
                availability.forEachIndexed { i, a ->
                    if (a > 0f) drawRect(Color(0x66FFFFFF).copy(alpha = 0.25f + 0.45f * a), Offset(i * w, y), Size(w + 0.5f, h))
                }
            } else if (duration > 0) {
                drawRoundRect(Color(0x80FFFFFF), Offset(0f, y), Size(size.width * (buffered.toFloat() / duration).coerceIn(0f, 1f), h), r)
            }
            drawRoundRect(Color(0xFF60CDFF), Offset(0f, y), Size(size.width * fraction, h), r)
            drawCircle(Color.White, radius = if (dragging) 10.dp.toPx() else 7.dp.toPx(), center = Offset(size.width * fraction, size.height / 2))
        }
    }
}

/** Subtitles (1), sound tracks (2) or speed (3): what the file has, the chosen one marked. */
@OptIn(UnstableApi::class)
@Composable
fun PlayerMenu(
    which: Int,
    controller: MediaController,
    onDismiss: () -> Unit,
    subSize: Int = 1,
    onSubSize: (Int) -> Unit = {},
    subPos: Int = 0,
    onSubPos: (Int) -> Unit = {},
) {
    val c = Ddm.colors
    Sheet(onDismiss) {
        when (which) {
            3 -> {
                Title(stringResource(R.string.player_speed))
                listOf(0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f).forEach { sp ->
                    Option("${String.format(Locale.ROOT, "%.2f", sp).trimEnd('0').trimEnd('.')}×", controller.playbackParameters.speed == sp) {
                        controller.playbackParameters = PlaybackParameters(sp)
                        onDismiss()
                    }
                }
            }
            else -> {
                val type = if (which == 1) C.TRACK_TYPE_TEXT else C.TRACK_TYPE_AUDIO
                Title(stringResource(if (which == 1) R.string.player_subtitles else R.string.player_sound_track))
                val groups = controller.currentTracks.groups.filter { it.type == type }
                if (which == 1) {
                    val none = groups.none { g -> (0 until g.length).any { g.isTrackSelected(it) } }
                    Option(stringResource(R.string.player_subtitles_off), none) {
                        controller.trackSelectionParameters = controller.trackSelectionParameters.buildUpon()
                            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true).build()
                        onDismiss()
                    }
                }
                if (groups.isEmpty()) {
                    Text(stringResource(R.string.player_none_found), color = c.textSecondary, modifier = Modifier.padding(24.dp))
                }
                groups.forEach { g ->
                    for (i in 0 until g.length) {
                        val f = g.getTrackFormat(i)
                        val name = listOfNotNull(
                            f.label,
                            f.language?.let { Locale.forLanguageTag(it).displayLanguage }?.takeIf { it.isNotBlank() && it != f.label },
                        ).joinToString(" · ").ifEmpty { stringResource(R.string.player_track, i + 1) }
                        Option(name, g.isTrackSelected(i)) {
                            controller.trackSelectionParameters = controller.trackSelectionParameters.buildUpon()
                                .setTrackTypeDisabled(type, false)
                                .setOverrideForType(TrackSelectionOverride(g.mediaTrackGroup, i))
                                .build()
                            onDismiss()
                        }
                    }
                }
                if (which == 1) {
                    // How they look: their size, and how high they sit.
                    Title(stringResource(R.string.player_sub_size))
                    Look.SUB_SIZE_NAMES.forEachIndexed { i, name -> Option(stringResource(name), subSize == i) { onSubSize(i) } }
                    Title(stringResource(R.string.player_sub_position))
                    Look.SUB_POSITION_NAMES.forEachIndexed { i, name -> Option(stringResource(name), subPos == i) { onSubPos(i) } }
                }
            }
        }
    }
}

@Composable
private fun Title(text: String) =
    Text(text, style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp))

@Composable
private fun Option(text: String, selected: Boolean, onClick: () -> Unit) {
    val c = Ddm.colors
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = if (selected) c.accent else c.text,
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 24.dp, vertical = 14.dp),
    )
}
