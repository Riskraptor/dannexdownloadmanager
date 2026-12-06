package ke.co.kavangi.dannex.player

import android.app.PendingIntent
import android.content.Intent
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import ke.co.kavangi.dannex.graph

/**
 * Dannex Player's playback, kept in a service of its own so sound goes on with the screen off
 * or the app left (background audio), with the lock screen's and the notification's controls.
 * Its notification and the lock screen open the player itself.
 */
@UnstableApi
class PlaybackService : MediaSessionService() {

    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val player = ExoPlayer.Builder(this)
            // A computer's or a torrent's stream that stalls is asked again many times before
            // the player gives up (and then the player itself tries again, see PlayerScreen).
            .setMediaSourceFactory(
                DefaultMediaSourceFactory(DdmDataSourceFactory(this, graph))
                    .setLoadErrorHandlingPolicy(androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy(12)),
            )
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setSeekBackIncrementMs(PlayerPrefs.seekMs(graph.settings.flow.value))
            .setSeekForwardIncrementMs(PlayerPrefs.seekMs(graph.settings.flow.value))
            // A torrent's pieces come in bursts: a little more ahead before playing on.
            .setLoadControl(
                DefaultLoadControl.Builder()
                    .setBufferDurationsMs(15_000, 60_000, 1_500, 3_000)
                    .build(),
            )
            .build()
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, PlayerActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaSession.Builder(this, player).setSessionActivity(open).build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        val p = session?.player
        // Swiped away: sound goes on only when it plays and background audio is on.
        if (p == null || !p.playWhenReady || p.mediaItemCount == 0 || !graph.settings.flow.value.backgroundAudio) {
            p?.pause()
            stopSelf()
        }
    }

    override fun onDestroy() {
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }
}
