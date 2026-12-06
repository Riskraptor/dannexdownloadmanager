package ke.co.kavangi.dannex.player

import android.app.PictureInPictureParams
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Rational
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import ke.co.kavangi.dannex.data.PlaybackEntity
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Titles
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale

/**
 * Dannex Player: plays the phone's downloads, a torrent's file while it downloads, a paired
 * computer's finished file, or any video or sound another app opens with it. Picture-in-picture
 * only while playing and only when the person leaves the player; sound goes on in the
 * background when they choose so.
 */
@androidx.annotation.OptIn(UnstableApi::class)
class PlayerActivity : ComponentActivity() {

    /** Below Android 13: its screens in the language chosen in Settings → Appearance. */
    override fun attachBaseContext(newBase: android.content.Context) {
        super.attachBaseContext(ke.co.kavangi.dannex.core.AppLanguage.wrap(newBase))
    }

    private var future: ListenableFuture<MediaController>? = null
    private var controller by mutableStateOf<MediaController?>(null)
    private var inPip by mutableStateOf(false)

    /** Whether the screen turns with the phone or is held by the person (kept if the activity is made again). */
    private var turn by mutableStateOf(Turn.FOLLOW)

    /** What is played now and what is beside it (for subtitles and the next episode). */
    private var current by mutableStateOf<Playing?>(null)

    data class Playing(
        val uri: Uri,
        val name: String,
        val title: String,
        val siblings: List<String>,
        val torrent: Pair<String, Int>?,
        val folder: String?,
        val remote: Pair<String, Long>?,
    ) {
        val video get() = !MediaKinds.isAudio(name)
        val key get() = uri.toString()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        askedAt = android.os.SystemClock.elapsedRealtime()
        enableEdgeToEdge()
        current = playingOf(intent)
        // Follows the phone unless a turn held before the activity was made again.
        turn = Turning.of(savedInstanceState?.getString(STATE_TURN))
        decidedFor = savedInstanceState?.getString(STATE_DECIDED)
        requestedOrientation = Turning.requested(turn)
        setContent {
            val look by graph.settings.flow.collectAsState()
            DdmTheme(ThemeChoice.DARK, look.accent, look.motion) {
                PlayerScreen(
                    controller = controller,
                    playing = current,
                    inPip = inPip,
                    onBack = { finish() },
                    onNext = ::playNext,
                    nextName = current?.let(::nextOf)?.name,
                    enterPip = { enterPip(force = true) },
                    turn = turn,
                    onRotate = ::rotate,
                )
            }
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        immersive(true)
    }

    override fun onStart() {
        super.onStart()
        val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
        val f = MediaController.Builder(this, token).buildAsync()
        future = f
        f.addListener({
            val c = runCatching { f.get() }.getOrNull() ?: return@addListener
            controller = c
            c.addListener(listener)
            val p = current ?: return@addListener
            if (c.currentMediaItem?.mediaId != p.key) load(c, p) else updatePip(c.isPlaying)
        }, MoreExecutors.directExecutor())
        savingLoop()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val p = playingOf(intent) ?: return
        askedAt = android.os.SystemClock.elapsedRealtime()
        current = p
        controller?.let { load(it, p) }
    }

    /** When the player was asked for something to play, for the time to its first frame (the log). */
    private var askedAt = 0L

    /** The item whose picture size was seen already (only its first may turn the player: once each). */
    private var decidedFor: String? = null

    private fun showsLandscape() = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE

    /** Asks Android for [t]: following the phone, or held upright or sideways. */
    private fun hold(t: Turn) {
        turn = t
        requestedOrientation = Turning.requested(t)
    }

    /** The rotate button: turned and held, or back to turning with the phone. */
    private fun rotate(): Turn {
        decidedFor = current?.key
        return Turning.tapped(turn, showsLandscape()).also(::hold)
    }

    private val listener = object : Player.Listener {
        override fun onVideoSizeChanged(videoSize: androidx.media3.common.VideoSize) {
            // The player turns with the phone; only "Wide videos open in landscape" turns it, once per item.
            val key = current?.key ?: return
            val next = Turning.forVideo(
                turn,
                graph.settings.flow.value.wideLandscape,
                videoSize.width,
                videoSize.height,
                decided = decidedFor == key,
                inPip = inPip,
                showsLandscape = showsLandscape(),
            )
            if (videoSize.width > 0 && videoSize.height > 0) decidedFor = key
            if (next != turn) hold(next)
        }

        override fun onRenderedFirstFrame() {
            if (askedAt > 0) {
                android.util.Log.i("DdmPlayer", "first frame after ${android.os.SystemClock.elapsedRealtime() - askedAt} ms: ${current?.uri?.scheme}")
                askedAt = 0
            }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            updatePip(isPlaying)
            if (!isPlaying) savePosition()
        }

        override fun onPlaybackStateChanged(state: Int) {
            if (state == Player.STATE_ENDED) {
                current?.let { p -> lifecycleScope.launch(Dispatchers.IO) { graph.db.playback().forget(p.key) } }
                if (graph.settings.flow.value.autoNextEpisode) playNext()
            }
        }
    }

    /** Play [p] from where the person left it (when resume is on). */
    private fun load(c: MediaController, p: Playing) {
        p.torrent?.let { (hash, index) -> graph.torrents.startStream(hash, index) }
        lifecycleScope.launch {
            val s = graph.settings.flow.value
            val resumeAt = if (s.resumePlayback) {
                withContext(Dispatchers.IO) { graph.db.playback().get(p.key) }
                    ?.takeIf { it.durationMs <= 0 || it.positionMs < it.durationMs - 10_000 }?.positionMs ?: 0
            } else {
                0
            }
            val item = MediaItem.Builder()
                .setUri(p.uri)
                .setMediaId(p.key)
                .setMediaMetadata(MediaMetadata.Builder().setTitle(p.title).setDisplayTitle(p.title).build())
                .setSubtitleConfigurations(subtitlesOf(p, s.subtitleLanguage.ifEmpty { Locale.getDefault().language }))
                .build()
            // Settings → Player: the sound's and the subtitles' languages chosen first, the speed it starts at.
            c.trackSelectionParameters = PlayerPrefs.tracks(c.trackSelectionParameters, s, Locale.getDefault().language)
            c.setMediaItem(item, resumeAt)
            c.setPlaybackSpeed(PlayerPrefs.speed(s))
            c.prepare()
            c.play()
        }
    }

    private fun subtitlesOf(p: Playing, language: String): List<MediaItem.SubtitleConfiguration> {
        val found = Subtitles.find(p.name, p.siblings, language)
        return found.mapIndexedNotNull { i, f ->
            val uri = when {
                p.torrent != null -> {
                    val idx = p.siblings.indexOf(f.name).takeIf { it >= 0 } ?: return@mapIndexedNotNull null
                    Media.torrent(p.torrent.first, idx)
                }
                p.folder != null -> Uri.fromFile(File(p.folder, f.name))
                else -> return@mapIndexedNotNull null
            }
            MediaItem.SubtitleConfiguration.Builder(uri)
                .setMimeType(f.mime)
                .setLanguage(f.language)
                .setLabel(f.name)
                .setSelectionFlags(if (i == 0 && f.language == language) C.SELECTION_FLAG_DEFAULT else 0)
                .build()
        }
    }

    /** The next episode beside what plays, as a [Playing]; null when there is none. */
    private fun nextOf(p: Playing): Playing? {
        val next = Episodes.next(p.name, p.siblings) ?: return null
        return when {
            p.torrent != null -> {
                val idx = p.siblings.indexOf(next).takeIf { it >= 0 } ?: return null
                p.copy(uri = Media.torrent(p.torrent.first, idx), name = next, title = titleOf(next), torrent = p.torrent.first to idx)
            }
            p.folder != null -> p.copy(uri = Uri.fromFile(File(p.folder, next)), name = next, title = titleOf(next))
            p.remote != null -> {
                val (computer, _) = p.remote
                val id = graph.computers.state(computer)?.list?.downloads?.firstOrNull { it.file == next }?.id ?: return null
                p.copy(uri = Media.remote(computer, id), name = next, title = titleOf(next), remote = computer to id)
            }
            else -> null
        }
    }

    private fun playNext() {
        val p = current ?: return
        val n = nextOf(p) ?: return
        p.torrent?.let { graph.torrents.stopStream(it.first) }
        current = n
        controller?.let { load(it, n) }
    }

    private fun savingLoop() {
        lifecycleScope.launch {
            while (true) {
                delay(5_000)
                if (controller?.isPlaying == true) savePosition()
            }
        }
    }

    private fun savePosition() {
        val c = controller ?: return
        val p = current ?: return
        val pos = c.currentPosition
        val dur = c.duration.takeIf { it != C.TIME_UNSET } ?: 0
        if (pos < 3_000) return
        lifecycleScope.launch(Dispatchers.IO) {
            graph.db.playback().upsert(PlaybackEntity(p.key, p.title, pos, dur, System.currentTimeMillis()))
        }
    }

    // ---- picture-in-picture -------------------------------------------------------------------

    private fun pipAllowed(playing: Boolean) =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && playing && current?.video == true && graph.settings.flow.value.pictureInPicture &&
            packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_PICTURE_IN_PICTURE)

    @androidx.annotation.RequiresApi(Build.VERSION_CODES.O)
    private fun pipParams(playing: Boolean): PictureInPictureParams {
        val size = controller?.videoSize
        val ratio = if (size != null && size.width > 0 && size.height > 0) {
            Rational(size.width, size.height).let { r ->
                // Android refuses ratios outside 1:2.39 .. 2.39:1.
                val v = r.toFloat()
                if (v > 2.39f) Rational(239, 100) else if (v < 1 / 2.39f) Rational(100, 239) else r
            }
        } else {
            Rational(16, 9)
        }
        return PictureInPictureParams.Builder().setAspectRatio(ratio).apply {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setAutoEnterEnabled(pipAllowed(playing))
                setSeamlessResizeEnabled(true)
            }
        }.build()
    }

    private fun updatePip(playing: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) runCatching { setPictureInPictureParams(pipParams(playing)) }
    }

    private fun enterPip(force: Boolean = false) {
        val playing = controller?.isPlaying == true
        // Picture in picture is Android 8 and later.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && (force || pipAllowed(playing))) {
            runCatching { enterPictureInPictureMode(pipParams(playing)) }
        }
    }

    /** Leaving the player (home, another app): picture-in-picture while it plays (Android 8–11). */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) enterPip()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        inPip = isInPictureInPictureMode
        // Closed from its window: playback stops with it.
        if (!isInPictureInPictureMode && lifecycle.currentState == androidx.lifecycle.Lifecycle.State.CREATED) controller?.pause()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(STATE_TURN, turn.name)
        outState.putString(STATE_DECIDED, decidedFor)
    }

    override fun onStop() {
        super.onStop()
        savePosition()
        val c = controller
        // Left without picture-in-picture: a video stops unless background sound is on; sound plays on.
        val pip = Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && isInPictureInPictureMode
        if (c != null && !pip && current?.video == true && !graph.settings.flow.value.backgroundAudio) c.pause()
        c?.removeListener(listener)
        future?.let { MediaController.releaseFuture(it) }
        future = null
        controller = null
    }

    override fun onDestroy() {
        if (isFinishing) {
            current?.torrent?.let { graph.torrents.stopStream(it.first) }
            // The player closed: a video stops; sound only goes on when background audio is on.
            if (current?.video == true || !graph.settings.flow.value.backgroundAudio) {
                val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
                val f = MediaController.Builder(applicationContext, token).buildAsync()
                f.addListener({
                    runCatching { f.get().run { stop(); clearMediaItems(); release() } }
                }, MoreExecutors.directExecutor())
            }
        }
        super.onDestroy()
    }

    private fun immersive(on: Boolean) {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val c = WindowInsetsControllerCompat(window, window.decorView)
        c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (on) c.hide(WindowInsetsCompat.Type.systemBars()) else c.show(WindowInsetsCompat.Type.systemBars())
    }

    private fun playingOf(intent: Intent?): Playing? {
        intent ?: return null
        val hash = intent.getStringExtra(EXTRA_TORRENT)
        val uri = intent.data ?: return null
        val name = intent.getStringExtra(EXTRA_NAME) ?: nameOf(uri)
        val siblings = intent.getStringArrayListExtra(EXTRA_SIBLINGS)
            ?: intent.getStringExtra(EXTRA_FOLDER)?.let { File(it).list()?.toList() }
            ?: emptyList()
        val remote = if (uri.scheme == Media.REMOTE) uri.host.orEmpty() to (uri.pathSegments.firstOrNull()?.toLongOrNull() ?: 0) else null
        return Playing(
            uri = uri,
            name = name,
            title = titleOf(name),
            siblings = siblings,
            torrent = hash?.let { it to intent.getIntExtra(EXTRA_INDEX, 0) },
            folder = intent.getStringExtra(EXTRA_FOLDER) ?: uri.takeIf { it.scheme == "file" }?.path?.let { File(it).parent },
            remote = remote,
        )
    }

    private fun nameOf(uri: Uri): String {
        if (uri.scheme == "content") {
            runCatching {
                contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) return c.getString(0)
                }
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/') ?: ""
    }

    private fun titleOf(name: String) = Titles.niceTitle(name.substringBeforeLast('.').ifEmpty { name })

    companion object {
        private const val EXTRA_NAME = "name"
        private const val EXTRA_SIBLINGS = "siblings"
        private const val EXTRA_TORRENT = "torrent"
        private const val EXTRA_INDEX = "index"
        private const val EXTRA_FOLDER = "folder"
        private const val STATE_TURN = "turn"
        private const val STATE_DECIDED = "turn_decided_for"

        /** Play [uri] (named [name]); [folder] or [remoteNames] give what is beside it. */
        fun play(context: Context, uri: Uri, name: String, folder: String? = null, remoteNames: List<String>? = null) {
            context.startActivity(
                Intent(context, PlayerActivity::class.java).setData(uri)
                    .putExtra(EXTRA_NAME, name)
                    .apply {
                        folder?.let { putExtra(EXTRA_FOLDER, it) }
                        remoteNames?.let { putStringArrayListExtra(EXTRA_SIBLINGS, ArrayList(it)) }
                        if (context !is android.app.Activity) addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    },
            )
        }

        /** Play file [index] of torrent [hash] while it downloads; [names] are its files' names. */
        fun playTorrent(context: Context, hash: String, index: Int, name: String, names: List<String>) {
            context.startActivity(
                Intent(context, PlayerActivity::class.java).setData(Media.torrent(hash, index))
                    .putExtra(EXTRA_NAME, name)
                    .putExtra(EXTRA_TORRENT, hash)
                    .putExtra(EXTRA_INDEX, index)
                    .putStringArrayListExtra(EXTRA_SIBLINGS, ArrayList(names))
                    .apply { if (context !is android.app.Activity) addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) },
            )
        }
    }
}
