package ke.co.kavangi.dannex.player

import android.app.Activity
import android.content.Context
import android.media.AudioManager
import android.view.WindowManager
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.FastForward
import androidx.compose.material.icons.rounded.Forward10
import androidx.compose.material.icons.rounded.Forward30
import androidx.compose.material.icons.rounded.Forward5
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Replay10
import androidx.compose.material.icons.rounded.Replay30
import androidx.compose.material.icons.rounded.Replay5
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.Audiotrack
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.ui.oneui.CometOrbit
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.roundToInt

private val Shade = Color(0x99000000)

/**
 * The player's face: the picture, and over it DDM's own controls (as the desktop's Dannex
 * Player: one bar low over a soft shade, a seek bar that shows what has come, the title at the
 * top). Gestures: swipe sideways to seek, up and down on the left for brightness and on the
 * right for the volume, double-tap either side to skip 10 s, tap to show or hide.
 */
@OptIn(UnstableApi::class)
@Composable
fun PlayerScreen(
    controller: MediaController?,
    playing: PlayerActivity.Playing?,
    inPip: Boolean,
    onBack: () -> Unit,
    onNext: () -> Unit,
    nextName: String?,
    enterPip: () -> Unit,
    turn: Turn,
    onRotate: () -> Turn,
) {
    val context = LocalContext.current
    val prefs by context.graph.settings.flow.collectAsStateWithLifecycle()
    val seekMs = PlayerPrefs.seekMs(prefs)
    var shown by remember { mutableStateOf(true) }
    var isPlaying by remember { mutableStateOf(false) }
    var buffering by remember { mutableStateOf(false) }
    var position by remember { mutableLongStateOf(0L) }
    var duration by remember { mutableLongStateOf(0L) }
    var buffered by remember { mutableLongStateOf(0L) }
    var availability by remember { mutableStateOf<FloatArray?>(null) }
    var gesture by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableIntStateOf(0) }
    var lastTouch by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var error by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf(PlayProblem.NONE) }
    var fit by rememberSaveable { mutableIntStateOf(0) }
    var subSize by rememberSaveable { mutableIntStateOf(1) }
    var subPos by rememberSaveable { mutableIntStateOf(0) }
    var retries by remember(playing) { mutableIntStateOf(0) }
    // The file that could be played last (its address): until it is the one asked for, that one is
    // starting. Its address, not a yes or no per file: the controller's listener outlives the file
    // it was made for, and would answer for the one before.
    var ready by remember { mutableStateOf<String?>(null) }
    val heldLandscape = stringResource(R.string.player_held_landscape)
    val heldPortrait = stringResource(R.string.player_held_portrait)
    val followsPhone = stringResource(R.string.player_follows_phone)

    DisposableEffect(controller) {
        val c = controller ?: return@DisposableEffect onDispose { }
        val l = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                isPlaying = player.isPlaying
                buffering = player.playbackState == Player.STATE_BUFFERING
                if (player.playbackState == Player.STATE_READY) ready = player.currentMediaItem?.mediaId
                error = player.playerError != null
                problem = problemOf(player.playerError)
            }
        }
        c.addListener(l)
        isPlaying = c.isPlaying
        if (c.playbackState == Player.STATE_READY) ready = c.currentMediaItem?.mediaId
        onDispose { c.removeListener(l) }
    }
    val wait = waitOf(playing?.key, ready, buffering, error, problem, retries)
    // Playing again: the next drop has all its tries.
    LaunchedEffect(isPlaying, playing) { if (isPlaying) retries = 0 }
    // The clock and what has come, four times a second.
    LaunchedEffect(controller, playing) {
        while (true) {
            controller?.let { c ->
                position = c.currentPosition
                duration = c.duration.takeIf { it != C.TIME_UNSET } ?: 0
                buffered = c.bufferedPosition
            }
            playing?.torrent?.let { (hash, index) -> availability = context.graph.torrents.availability(hash, index, 120) }
            delay(250)
        }
    }
    // Controls go after a while of playing untouched.
    LaunchedEffect(shown, isPlaying, lastTouch) {
        if (shown && isPlaying) {
            delay(3_500)
            shown = false
        }
    }
    LaunchedEffect(gesture) {
        if (gesture != null) {
            delay(900)
            gesture = null
        }
    }

    Box(Modifier.fillMaxSize().background(Color.Black).testTag("player")) {
        AndroidView(
            factory = { ctx ->
                PlayerView(ctx).apply {
                    useController = false
                    resizeMode = AspectRatioFrameLayout.RESIZE_MODE_FIT
                    setShutterBackgroundColor(android.graphics.Color.BLACK)
                    setKeepContentOnPlayerReset(true)
                }
            },
            update = {
                it.player = controller
                it.resizeMode = Look.FITS[fit]
                it.subtitleView?.setFractionalTextSize(PlayerPrefs.subtitleSize(Look.SUB_SIZES[subSize], prefs))
                it.subtitleView?.setStyle(PlayerPrefs.captionStyle(prefs))
                it.subtitleView?.setBottomPaddingFraction(Look.SUB_POSITIONS[subPos])
            },
            modifier = Modifier.fillMaxSize(),
        )
        if (playing != null && !playing.video) {
            Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                // Its tile; the comet goes round it while it starts or waits for more.
                Box(Modifier.size(200.dp), contentAlignment = Alignment.Center) {
                    if (wait != Wait.NONE) CometOrbit(size = 200.dp, track = Color.White.copy(alpha = 0.14f))
                    Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(160.dp))
                }
                Spacer(Modifier.size(16.dp))
                Text(playing.title, style = MaterialTheme.typography.titleLarge, color = Color.White, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (!inPip) {
            Gestures(
                controller = controller,
                onTap = {
                    shown = !shown
                    lastTouch = System.currentTimeMillis()
                },
                onFeedback = { gesture = it },
                duration = duration,
                swipes = prefs.playerGestures,
                seekMs = seekMs,
            )
        }
        if (wait != Wait.NONE) {
            // The comet round the middle (round the play button while the controls show); an audio
            // file's goes round its tile, above.
            if (playing?.video != false) {
                CometOrbit(Modifier.align(Alignment.Center), size = if (inPip) 48.dp else 112.dp, track = Color.White.copy(alpha = 0.16f))
            }
            val torrent = playing?.torrent
            if (wait == Wait.AGAIN) {
                if (!inPip) Pill(stringResource(R.string.player_reconnecting), Modifier.align(Alignment.Center).padding(top = 190.dp))
            } else if (torrent != null) {
                // A torrent waits for its pieces: how many peers it has, never a black screen alone.
                val torrents by context.graph.torrents.torrents.collectAsStateWithLifecycle()
                val t = torrents.firstOrNull { it.hash == torrent.first }
                Pill(
                    pluralStringResource(R.plurals.player_waiting_pieces, t?.peers ?: 0, t?.peers ?: 0),
                    Modifier.align(Alignment.Center).padding(top = 190.dp),
                )
            } else if (wait == Wait.STARTING && !inPip && playing?.remote != null && playing.video) {
                // A computer's file starting: which computer it comes from.
                val from = remember(playing) { context.graph.computers.list.value.firstOrNull { it.caSha256 == playing.remote.first }?.name }
                if (from != null) Pill(stringResource(R.string.player_from, from), Modifier.align(Alignment.Center).padding(top = 190.dp))
            }
        }
        // The network dropped (a computer asleep, a tunnel moving): tried again every few seconds,
        // from where it was.
        LaunchedEffect(problem, retries) {
            if (problem == PlayProblem.NETWORK && controller != null && retries < AGAIN_TRIES) {
                kotlinx.coroutines.delay(3_000)
                retries++
                controller.prepare()
                controller.playWhenReady = true
            }
        }
        gesture?.let { g ->
            Text(
                g,
                style = MaterialTheme.typography.titleLarge,
                color = Color.White,
                modifier = Modifier.align(Alignment.Center).clip(CircleShape).background(Shade).padding(horizontal = 22.dp, vertical = 12.dp),
            )
        }
        // A computer's file: it says why (moved, not far enough yet, gone from its list).
        var why by remember(playing) { mutableStateOf<String?>(null) }
        LaunchedEffect(error, playing) {
            val (computer, id) = playing?.remote ?: return@LaunchedEffect
            if (!error) return@LaunchedEffect
            val g = context.graph
            why = g.computers.target(computer)?.let { g.client.fileProblem(it, id) }
        }
        if (wait == Wait.AGAIN) {
            // Said above, with the comet.
        } else if (error && !inPip && problem == PlayProblem.FORMAT && playing != null && playing.remote == null && playing.torrent == null) {
            Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                Pill(stringResource(R.string.player_format_error))
                Spacer(Modifier.size(14.dp))
                ke.co.kavangi.dannex.ui.oneui.PillButton(stringResource(R.string.action_open_elsewhere)) {
                    openElsewhere(context, playing.uri, playing.name)
                }
            }
        } else if (error && !inPip) {
            Text(
                when (why) {
                    "gone" -> stringResource(R.string.player_file_gone)
                    "not-ready" -> stringResource(R.string.player_file_not_ready)
                    "no-such-download" -> stringResource(R.string.player_file_no_download)
                    "unreachable" -> stringResource(R.string.player_file_unreachable)
                    else -> stringResource(if (playing?.remote != null) R.string.player_remote_error else R.string.player_error)
                },
                color = Color.White,
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.align(Alignment.Center).clip(CircleShape).background(Shade).padding(horizontal = 22.dp, vertical = 12.dp),
            )
        }
        AnimatedVisibility(visible = shown && !inPip, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.fillMaxSize()) {
            Controls(
                title = playing?.title.orEmpty(),
                isPlaying = isPlaying,
                position = position,
                duration = duration,
                buffered = buffered,
                availability = availability,
                nextName = nextName,
                video = playing?.video != false,
                onBack = onBack,
                onPlayPause = {
                    lastTouch = System.currentTimeMillis()
                    controller?.let { if (it.isPlaying) it.pause() else it.play() }
                },
                onSeek = { ms ->
                    lastTouch = System.currentTimeMillis()
                    controller?.seekTo(ms)
                },
                onSkip = { delta ->
                    lastTouch = System.currentTimeMillis()
                    controller?.let { it.seekTo((it.currentPosition + delta).coerceIn(0, it.duration.coerceAtLeast(0))) }
                },
                onNext = onNext,
                onMenu = { menu = it },
                onPip = enterPip,
                fit = fit,
                onFit = {
                    fit = (fit + 1) % Look.FITS.size
                    lastTouch = System.currentTimeMillis()
                },
                fitName = stringResource(Look.FIT_NAMES[(fit + 1) % Look.FITS.size]),
                onFeedback = { gesture = it },
                seekMs = seekMs,
                held = turn.held,
                onRotate = {
                    lastTouch = System.currentTimeMillis()
                    gesture = when (onRotate()) {
                        Turn.LANDSCAPE -> heldLandscape
                        Turn.PORTRAIT -> heldPortrait
                        Turn.FOLLOW -> followsPhone
                    }
                },
            )
        }
    }
    if (menu != 0 && controller != null) {
        PlayerMenu(
            which = menu, controller = controller, onDismiss = { menu = 0 },
            subSize = subSize, onSubSize = { subSize = it }, subPos = subPos, onSubPos = { subPos = it },
        )
    }
}

/** The gestures over the picture. */
@Composable
private fun Gestures(
    controller: MediaController?,
    onTap: () -> Unit,
    onFeedback: (String) -> Unit,
    duration: Long,
    swipes: Boolean = true,
    seekMs: Long = 10_000,
) {
    val context = LocalContext.current
    val audio = remember { context.getSystemService(Context.AUDIO_SERVICE) as AudioManager }
    val skip = (seekMs / 1000).toInt()
    val back10 = pluralStringResource(R.plurals.player_back_n, skip, skip)
    val fwd10 = pluralStringResource(R.plurals.player_forward_n, skip, skip)
    val brightnessWord = stringResource(R.string.player_brightness)
    val volumeWord = stringResource(R.string.player_volume)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = constraints.maxWidth.toFloat()
        val height = constraints.maxHeight.toFloat()
        var mode by remember { mutableIntStateOf(0) } // 0 none, 1 seek, 2 brightness, 3 volume
        var seekTo by remember { mutableLongStateOf(0L) }
        var startPos by remember { mutableLongStateOf(0L) }
        var level by remember { mutableFloatStateOf(0f) }
        Box(
            Modifier
                .fillMaxSize()
                .pointerInput(controller, swipes, seekMs) {
                    // Settings → Player → Gestures off: a tap shows the controls, nothing more.
                    if (!swipes) {
                        detectTapGestures(onTap = { onTap() })
                        return@pointerInput
                    }
                    detectTapGestures(
                        onTap = { onTap() },
                        onDoubleTap = { o ->
                            val c = controller ?: return@detectTapGestures
                            val delta = if (o.x < width / 2) -seekMs else seekMs
                            c.seekTo((c.currentPosition + delta).coerceIn(0, c.duration.coerceAtLeast(0)))
                            onFeedback(if (delta < 0) back10 else fwd10)
                        },
                    )
                }
                .pointerInput(controller, duration, swipes) {
                    if (!swipes) return@pointerInput
                    detectDragGestures(
                        onDragStart = { o ->
                            mode = 0
                            startPos = controller?.currentPosition ?: 0
                            seekTo = startPos
                            level = if (o.x < width / 2) currentBrightness(context) else
                                audio.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
                        },
                        onDragEnd = {
                            if (mode == 1) controller?.seekTo(seekTo)
                            mode = 0
                        },
                        onDrag = { change, drag ->
                            change.consume()
                            if (mode == 0) {
                                mode = if (abs(drag.x) > abs(drag.y)) 1 else if (change.position.x < width / 2) 2 else 3
                            }
                            when (mode) {
                                1 -> {
                                    // A screen's width is 90 seconds (the whole of a short clip).
                                    val span = minOf(90_000L, duration.coerceAtLeast(1))
                                    seekTo = (seekTo + (drag.x / width * span).toLong()).coerceIn(0, duration.coerceAtLeast(0))
                                    val d = seekTo - startPos
                                    onFeedback((if (d >= 0) "+" else "−") + Units.clock(abs(d)) + "  ·  " + Units.clock(seekTo))
                                }
                                2 -> {
                                    level = (level - drag.y / height).coerceIn(0.01f, 1f)
                                    setBrightness(context, level)
                                    onFeedback("$brightnessWord ${(level * 100).roundToInt()}%")
                                }
                                3 -> {
                                    level = (level - drag.y / height).coerceIn(0f, 1f)
                                    val max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
                                    audio.setStreamVolume(AudioManager.STREAM_MUSIC, (level * max).roundToInt(), 0)
                                    onFeedback("$volumeWord ${(level * 100).roundToInt()}%")
                                }
                            }
                        },
                    )
                },
        )
    }
}

private fun currentBrightness(context: Context): Float {
    val w = (context as? Activity)?.window ?: return 0.5f
    val b = w.attributes.screenBrightness
    return if (b >= 0) b else runCatching {
        android.provider.Settings.System.getInt(context.contentResolver, android.provider.Settings.System.SCREEN_BRIGHTNESS) / 255f
    }.getOrDefault(0.5f)
}

private fun setBrightness(context: Context, v: Float) {
    val w = (context as? Activity)?.window ?: return
    w.attributes = w.attributes.apply { screenBrightness = v.coerceIn(0.01f, 1f) }
    w.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
}

@Composable
private fun Controls(
    title: String,
    isPlaying: Boolean,
    position: Long,
    duration: Long,
    buffered: Long,
    availability: FloatArray?,
    nextName: String?,
    video: Boolean,
    onBack: () -> Unit,
    onPlayPause: () -> Unit,
    onSeek: (Long) -> Unit,
    onSkip: (Long) -> Unit,
    onNext: () -> Unit,
    onMenu: (Int) -> Unit,
    onPip: () -> Unit,
    fit: Int,
    onFit: () -> Unit,
    fitName: String,
    onFeedback: (String) -> Unit,
    seekMs: Long = 10_000,
    held: Boolean,
    onRotate: () -> Unit,
) {
    val seconds = (seekMs / 1000).toInt()
    var remaining by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize()) {
        // The top: back, the title, the menus.
        Row(
            Modifier.fillMaxWidth().background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(Shade, Color.Transparent)))
                .windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = stringResource(R.string.action_back), tint = Color.White)
            }
            Text(title, color = Color.White, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            IconButton(onClick = { onMenu(1) }) { Icon(Icons.Rounded.Subtitles, stringResource(R.string.player_subtitles), tint = Color.White) }
            IconButton(onClick = { onMenu(2) }) { Icon(Icons.Rounded.Audiotrack, stringResource(R.string.player_sound_track), tint = Color.White) }
            IconButton(onClick = { onMenu(3) }) { Icon(Icons.Rounded.Speed, stringResource(R.string.player_speed), tint = Color.White) }
            if (video) IconButton(onClick = onPip) { Icon(Icons.Rounded.PictureInPictureAlt, stringResource(R.string.player_pip), tint = Color.White) }
        }
        // The middle: back 10 s, play or pause, forward 10 s.
        Row(Modifier.align(Alignment.Center), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(28.dp)) {
            RoundButton(
                when (seconds) {
                    5 -> Icons.Rounded.Replay5
                    10 -> Icons.Rounded.Replay10
                    30 -> Icons.Rounded.Replay30
                    else -> Icons.Rounded.Replay
                },
                pluralStringResource(R.plurals.player_back_n, seconds, seconds), 56,
            ) { onSkip(-seekMs) }
            RoundButton(if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, stringResource(if (isPlaying) R.string.action_pause else R.string.action_play), 76, onPlayPause)
            RoundButton(
                when (seconds) {
                    5 -> Icons.Rounded.Forward5
                    10 -> Icons.Rounded.Forward10
                    30 -> Icons.Rounded.Forward30
                    else -> Icons.Rounded.FastForward
                },
                pluralStringResource(R.plurals.player_forward_n, seconds, seconds), 56,
            ) { onSkip(seekMs) }
        }
        // The bottom: the seek bar, the times, the next episode.
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(Color.Transparent, Shade)))
                .windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 16.dp, vertical = 8.dp),
        ) {
            SeekBar(position, duration, buffered, availability, onSeek)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(Units.clock(position), color = Color.White, style = MaterialTheme.typography.labelMedium)
                Spacer(Modifier.weight(1f))
                if (nextName != null) {
                    Row(
                        Modifier.clip(CircleShape).background(Color(0x33FFFFFF)).padding(horizontal = 12.dp, vertical = 6.dp)
                            .pointerInput(Unit) { detectTapGestures { onNext() } },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Rounded.SkipNext, contentDescription = null, tint = Color.White, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(stringResource(R.string.player_next_episode), color = Color.White, style = MaterialTheme.typography.labelMedium)
                    }
                    Spacer(Modifier.width(12.dp))
                }
                Text(
                    if (remaining && duration > 0) "−" + Units.clock(duration - position) else Units.clock(duration),
                    color = Color.White,
                    style = MaterialTheme.typography.labelMedium,
                    modifier = Modifier.pointerInput(Unit) { detectTapGestures { remaining = !remaining } },
                )
                if (video) {
                    Spacer(Modifier.width(4.dp))
                    PlayerTools(
                        fit = fit,
                        onFit = {
                            onFit()
                            onFeedback(fitName)
                        },
                        held = held,
                        onRotate = onRotate,
                    )
                }
            }
        }
    }
}

@Composable
private fun RoundButton(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, size: Int, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.size(size.dp).clip(CircleShape).background(Shade)) {
        Icon(icon, contentDescription = label, tint = Color.White, modifier = Modifier.size((size * 0.55f).dp))
    }
}
