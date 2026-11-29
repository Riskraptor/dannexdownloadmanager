package com.example.ui.screens.player

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.Context
import android.graphics.Rect
import android.media.AudioManager
import android.os.Build
import android.util.Rational
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Forward10
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PictureInPictureAlt
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Replay10
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.outlined.Audiotrack
import androidx.compose.material.icons.outlined.Speed
import androidx.compose.material.icons.outlined.Subtitles
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.PlayerView
import com.example.R
import com.example.downloads.DownloadPlanner
import com.example.ui.theme.MonoFontFamily
import com.example.ui.viewmodels.PlayerViewModel
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

/**
 * Dannex Player — calm, low-latency Media3 player with custom gesture controls,
 * buffered progress bar, sidecar subtitles, audio tracks, playback speed, next episode, and PiP.
 */
@OptIn(UnstableApi::class)
@Composable
fun DannexPlayerScreen(
    mediaKey: String,
    viewModel: PlayerViewModel,
    onPlayNext: (String) -> Unit,
    onBack: () -> Unit
) {
    val context = LocalContext.current
    val activeItem by viewModel.activeItem.collectAsStateWithLifecycle()
    val subtitleTracks by viewModel.subtitleTracks.collectAsStateWithLifecycle()
    val audioTracks by viewModel.audioTracks.collectAsStateWithLifecycle()
    val playbackSpeed by viewModel.playbackSpeed.collectAsStateWithLifecycle()

    val player = remember(mediaKey) { viewModel.obtainPlayerFor(mediaKey) }
    var controlsVisible by remember { mutableStateOf(true) }
    var controlsLocked by remember { mutableStateOf(false) }
    var isPlaying by remember { mutableStateOf(player.isPlaying) }
    var currentPosMs by remember { mutableLongStateOf(0L) }
    var bufferedPosMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var isScrubbing by remember { mutableStateOf(false) }
    var scrubPositionMs by remember { mutableLongStateOf(0L) }

    var gestureOverlayText by remember { mutableStateOf<String?>(null) }
    var containerSize by remember { mutableStateOf(IntSize.Zero) }

    var showSubtitlesDialog by remember { mutableStateOf(false) }
    var showAudioDialog by remember { mutableStateOf(false) }
    var showSpeedDialog by remember { mutableStateOf(false) }

    val audioManager = remember {
        context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    }

    LaunchedEffect(player) {
        while (true) {
            isPlaying = player.isPlaying
            if (!isScrubbing) {
                currentPosMs = player.currentPosition.coerceAtLeast(0L)
            }
            bufferedPosMs = player.bufferedPosition.coerceAtLeast(0L)
            durationMs = player.duration.coerceAtLeast(0L)
            delay(250L)
        }
    }

    LaunchedEffect(gestureOverlayText) {
        if (gestureOverlayText != null) {
            delay(1_100L)
            gestureOverlayText = null
        }
    }

    var videoSourceRect by remember { mutableStateOf(Rect()) }

    DisposableEffect(Unit) {
        onDispose {
            viewModel.saveProgress()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                (context as? Activity)?.setPictureInPictureParams(
                    PictureInPictureParams.Builder()
                        .setAutoEnterEnabled(false)
                        .build()
                )
            }
        }
    }

    val nextMedia = remember(activeItem) { viewModel.nextEpisode() }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black)
            .onSizeChanged { containerSize = it }
            .pointerInput(controlsLocked, durationMs) {
                detectTapGestures(
                    onTap = { controlsVisible = !controlsVisible },
                    onDoubleTap = { offset ->
                        if (controlsLocked) return@detectTapGestures
                        val half = containerSize.width / 2f
                        if (offset.x < half) {
                            val target = (player.currentPosition - 10_000L).coerceAtLeast(0L)
                            player.seekTo(target)
                            gestureOverlayText = "-10s"
                        } else {
                            val maxDur = player.duration.coerceAtLeast(0L)
                            val target = if (maxDur > 0L) {
                                (player.currentPosition + 10_000L).coerceAtMost(maxDur)
                            } else {
                                player.currentPosition + 10_000L
                            }
                            player.seekTo(target)
                            gestureOverlayText = "+10s"
                        }
                    }
                )
            }
            .pointerInput(controlsLocked) {
                if (controlsLocked) return@pointerInput
                var accumulatedDeltaMs = 0L
                detectHorizontalDragGestures(
                    onDragStart = {
                        accumulatedDeltaMs = 0L
                        isScrubbing = true
                    },
                    onHorizontalDrag = { _, dragAmount ->
                        val width = containerSize.width.coerceAtLeast(1)
                        val delta = ((dragAmount / width) * 90_000f).toLong()
                        accumulatedDeltaMs += delta
                        val preview = (player.currentPosition + accumulatedDeltaMs)
                            .coerceIn(0L, player.duration.coerceAtLeast(0L))
                        scrubPositionMs = preview
                        val sign = if (accumulatedDeltaMs >= 0) "+" else "-"
                        gestureOverlayText = "$sign${DownloadPlanner.formatDuration(kotlin.math.abs(accumulatedDeltaMs) / 1000L)}"
                    },
                    onDragEnd = {
                        player.seekTo(scrubPositionMs)
                        isScrubbing = false
                    },
                    onDragCancel = {
                        isScrubbing = false
                    }
                )
            }
            .pointerInput(controlsLocked) {
                if (controlsLocked) return@pointerInput
                detectVerticalDragGestures { change, dragAmount ->
                    val half = containerSize.width / 2f
                    val deltaFraction = -dragAmount / containerSize.height.coerceAtLeast(1)
                    if (change.position.x < half) {
                        val activity = context as? Activity ?: return@detectVerticalDragGestures
                        val lp = activity.window.attributes
                        val current = if (lp.screenBrightness < 0f) 0.5f else lp.screenBrightness
                        val next = (current + deltaFraction).coerceIn(0.05f, 1f)
                        lp.screenBrightness = next
                        activity.window.attributes = lp
                        gestureOverlayText = context.getString(R.string.player_brightness_pct, (next * 100).roundToInt())
                    } else {
                        val maxVol = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
                        val curVol = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
                        val step = (deltaFraction * maxVol * 1.5f).roundToInt()
                        if (step != 0) {
                            val nextVol = (curVol + step).coerceIn(0, maxVol)
                            audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, nextVol, 0)
                            val pct = if (maxVol > 0) (nextVol * 100) / maxVol else 0
                            gestureOverlayText = context.getString(R.string.player_volume_pct, pct)
                        }
                    }
                }
            }
    ) {
        AndroidView(
            factory = { ctx ->
                PlayerView(ctx).apply {
                    useController = false
                    this.player = player
                    keepScreenOn = true
                }
            },
            update = { view ->
                if (view.player !== player) {
                    view.player = player
                }
            },
            modifier = Modifier
                .fillMaxSize()
                .onGloballyPositioned { coords ->
                    val b = coords.boundsInWindow()
                    val r = Rect(
                        b.left.roundToInt(),
                        b.top.roundToInt(),
                        b.right.roundToInt(),
                        b.bottom.roundToInt()
                    )
                    if (r != videoSourceRect && !r.isEmpty) {
                        videoSourceRect = r
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                            (context as? Activity)?.setPictureInPictureParams(
                                PictureInPictureParams.Builder()
                                    .setAspectRatio(Rational(16, 9))
                                    .setSourceRectHint(r)
                                    .setAutoEnterEnabled(true)
                                    .build()
                            )
                        }
                    }
                }
        )

        // Gesture HUD
        gestureOverlayText?.let { hudText ->
            Surface(
                color = Color.Black.copy(alpha = 0.72f),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.align(Alignment.Center)
            ) {
                Text(
                    text = hudText,
                    style = MaterialTheme.typography.titleMedium.copy(fontFamily = MonoFontFamily),
                    color = Color.White,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp)
                )
            }
        }

        AnimatedVisibility(
            visible = controlsVisible,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier.fillMaxSize()
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(
                                Color.Black.copy(alpha = 0.65f),
                                Color.Transparent,
                                Color.Black.copy(alpha = 0.75f)
                            )
                        )
                    )
                    .windowInsetsPadding(WindowInsets.safeDrawing)
            ) {
                if (controlsLocked) {
                    IconButton(
                        onClick = { controlsLocked = false },
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .padding(16.dp)
                            .testTag("player_unlock_button")
                    ) {
                        Icon(
                            imageVector = Icons.Filled.Lock,
                            contentDescription = stringResource(R.string.cd_player_lock),
                            tint = Color.White
                        )
                    }
                } else {
                    // Top Bar
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.TopCenter)
                            .padding(horizontal = 8.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        IconButton(
                            onClick = {
                                viewModel.saveProgress()
                                onBack()
                            },
                            modifier = Modifier.testTag("player_back_button")
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Filled.ArrowBack,
                                contentDescription = stringResource(R.string.cd_player_back),
                                tint = Color.White
                            )
                        }
                        Text(
                            text = activeItem?.title.orEmpty(),
                            style = MaterialTheme.typography.titleMedium,
                            color = Color.White,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f)
                        )
                        IconButton(
                            onClick = {
                                val activity = context as? Activity ?: return@IconButton
                                val builder = PictureInPictureParams.Builder()
                                    .setAspectRatio(Rational(16, 9))
                                if (!videoSourceRect.isEmpty) {
                                    builder.setSourceRectHint(videoSourceRect)
                                }
                                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                                    builder.setAutoEnterEnabled(true)
                                }
                                activity.enterPictureInPictureMode(builder.build())
                            },
                            modifier = Modifier.testTag("player_pip_button")
                        ) {
                            Icon(
                                imageVector = Icons.Filled.PictureInPictureAlt,
                                contentDescription = stringResource(R.string.cd_player_pip),
                                tint = Color.White
                            )
                        }
                        IconButton(
                            onClick = { controlsLocked = true },
                            modifier = Modifier.testTag("player_lock_button")
                        ) {
                            Icon(
                                imageVector = Icons.Filled.LockOpen,
                                contentDescription = stringResource(R.string.cd_player_lock),
                                tint = Color.White
                            )
                        }
                    }

                    // Center transport controls
                    Row(
                        modifier = Modifier.align(Alignment.Center),
                        horizontalArrangement = Arrangement.spacedBy(28.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        IconButton(
                            onClick = {
                                player.seekTo((player.currentPosition - 10_000L).coerceAtLeast(0L))
                            },
                            modifier = Modifier
                                .size(52.dp)
                                .testTag("player_rewind_button")
                        ) {
                            Icon(
                                imageVector = Icons.Filled.Replay10,
                                contentDescription = stringResource(R.string.cd_player_rewind),
                                tint = Color.White,
                                modifier = Modifier.size(34.dp)
                            )
                        }

                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.primary,
                            contentColor = MaterialTheme.colorScheme.onPrimary,
                            modifier = Modifier.size(64.dp)
                        ) {
                            IconButton(
                                onClick = {
                                    if (player.isPlaying) player.pause() else player.play()
                                },
                                modifier = Modifier
                                    .fillMaxSize()
                                    .testTag("player_play_pause_button")
                            ) {
                                Icon(
                                    imageVector = if (isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                                    contentDescription = stringResource(R.string.cd_player_play_pause),
                                    modifier = Modifier.size(36.dp)
                                )
                            }
                        }

                        IconButton(
                            onClick = {
                                val maxDur = player.duration.coerceAtLeast(0L)
                                val next = if (maxDur > 0L) {
                                    (player.currentPosition + 10_000L).coerceAtMost(maxDur)
                                } else {
                                    player.currentPosition + 10_000L
                                }
                                player.seekTo(next)
                            },
                            modifier = Modifier
                                .size(52.dp)
                                .testTag("player_forward_button")
                        ) {
                            Icon(
                                imageVector = Icons.Filled.Forward10,
                                contentDescription = stringResource(R.string.cd_player_forward),
                                tint = Color.White,
                                modifier = Modifier.size(34.dp)
                            )
                        }
                    }

                    // Bottom bar: buffered + active seekbar + track/speed buttons
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.BottomCenter)
                            .padding(horizontal = 16.dp, vertical = 12.dp)
                    ) {
                        val displayPos = if (isScrubbing) scrubPositionMs else currentPosMs
                        val safeDur = durationMs.coerceAtLeast(1L)
                        val sliderVal = (displayPos.toFloat() / safeDur.toFloat()).coerceIn(0f, 1f)
                        val bufferedFraction = (bufferedPosMs.toFloat() / safeDur.toFloat()).coerceIn(0f, 1f)

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(
                                text = DownloadPlanner.formatDuration(displayPos / 1000L),
                                style = MaterialTheme.typography.labelSmall.copy(fontFamily = MonoFontFamily),
                                color = Color.White
                            )
                            Text(
                                text = DownloadPlanner.formatDuration(durationMs / 1000L),
                                style = MaterialTheme.typography.labelSmall.copy(fontFamily = MonoFontFamily),
                                color = Color.White.copy(alpha = 0.8f)
                            )
                        }

                        Box(contentAlignment = Alignment.CenterStart) {
                            // Buffered / downloaded track preview bar
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(bufferedFraction)
                                    .height(4.dp)
                                    .background(Color.White.copy(alpha = 0.45f), RoundedCornerShape(2.dp))
                            )
                            Slider(
                                value = sliderVal,
                                onValueChange = { frac ->
                                    isScrubbing = true
                                    scrubPositionMs = (frac * safeDur).toLong()
                                },
                                onValueChangeFinished = {
                                    player.seekTo(scrubPositionMs)
                                    isScrubbing = false
                                },
                                colors = SliderDefaults.colors(
                                    thumbColor = MaterialTheme.colorScheme.primary,
                                    activeTrackColor = MaterialTheme.colorScheme.primary,
                                    inactiveTrackColor = Color.White.copy(alpha = 0.2f)
                                ),
                                modifier = Modifier.testTag("player_seekbar")
                            )
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Row {
                                IconButton(
                                    onClick = { showSubtitlesDialog = true },
                                    modifier = Modifier.testTag("player_subtitles_button")
                                ) {
                                    Icon(
                                        imageVector = Icons.Outlined.Subtitles,
                                        contentDescription = stringResource(R.string.cd_player_subtitles),
                                        tint = Color.White
                                    )
                                }
                                IconButton(
                                    onClick = { showAudioDialog = true },
                                    modifier = Modifier.testTag("player_audio_button")
                                ) {
                                    Icon(
                                        imageVector = Icons.Outlined.Audiotrack,
                                        contentDescription = stringResource(R.string.cd_player_audio),
                                        tint = Color.White
                                    )
                                }
                                TextButton(
                                    onClick = { showSpeedDialog = true },
                                    modifier = Modifier.testTag("player_speed_button")
                                ) {
                                    Icon(
                                        imageVector = Icons.Outlined.Speed,
                                        contentDescription = stringResource(R.string.cd_player_speed),
                                        tint = Color.White,
                                        modifier = Modifier.size(18.dp)
                                    )
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Text(
                                        text = "${playbackSpeed}x",
                                        color = Color.White,
                                        style = MaterialTheme.typography.labelMedium
                                    )
                                }
                            }

                            if (nextMedia != null) {
                                TextButton(
                                    onClick = {
                                        viewModel.saveProgress()
                                        onPlayNext(nextMedia.mediaKey)
                                    },
                                    modifier = Modifier.testTag("player_next_episode_button")
                                ) {
                                    Text(
                                        text = stringResource(R.string.cd_player_next),
                                        color = Color.White
                                    )
                                    Spacer(modifier = Modifier.width(4.dp))
                                    Icon(
                                        imageVector = Icons.Filled.SkipNext,
                                        contentDescription = null,
                                        tint = Color.White
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (showSubtitlesDialog) {
        AlertDialog(
            onDismissRequest = { showSubtitlesDialog = false },
            title = { Text(stringResource(R.string.player_subtitles_title)) },
            text = {
                Column {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        RadioButton(
                            selected = subtitleTracks.none { it.selected },
                            onClick = {
                                viewModel.selectSubtitleTrack(null)
                                showSubtitlesDialog = false
                            }
                        )
                        Text(stringResource(R.string.player_subtitles_off))
                    }
                    subtitleTracks.forEach { track ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            RadioButton(
                                selected = track.selected,
                                onClick = {
                                    viewModel.selectSubtitleTrack(track)
                                    showSubtitlesDialog = false
                                }
                            )
                            Text("${track.label} (${track.language})")
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showSubtitlesDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }

    if (showAudioDialog) {
        AlertDialog(
            onDismissRequest = { showAudioDialog = false },
            title = { Text(stringResource(R.string.player_audio_title)) },
            text = {
                Column {
                    audioTracks.forEach { track ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            RadioButton(
                                selected = track.selected,
                                onClick = {
                                    viewModel.selectAudioTrack(track)
                                    showAudioDialog = false
                                }
                            )
                            Text("${track.label} (${track.language})")
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showAudioDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }

    if (showSpeedDialog) {
        val speeds = listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f)
        AlertDialog(
            onDismissRequest = { showSpeedDialog = false },
            title = { Text(stringResource(R.string.player_speed_title)) },
            text = {
                Column {
                    speeds.forEach { spd ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            RadioButton(
                                selected = playbackSpeed == spd,
                                onClick = {
                                    viewModel.setPlaybackSpeed(spd)
                                    showSpeedDialog = false
                                }
                            )
                            Text("${spd}x")
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showSpeedDialog = false }) {
                    Text(stringResource(R.string.action_close))
                }
            }
        )
    }
}
