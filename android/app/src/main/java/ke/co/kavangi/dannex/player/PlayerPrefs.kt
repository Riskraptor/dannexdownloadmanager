package ke.co.kavangi.dannex.player

import android.graphics.Typeface
import androidx.annotation.OptIn
import androidx.media3.common.TrackSelectionParameters
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.CaptionStyleCompat
import ke.co.kavangi.dannex.data.Settings

/** What Settings → Player asks of the player, decided apart from it (tested on its own). */
object PlayerPrefs {
    /** The sound's and the subtitles' languages chosen first ([phone]'s when not set). */
    fun tracks(base: TrackSelectionParameters, s: Settings, phone: String): TrackSelectionParameters =
        base.buildUpon()
            .setPreferredAudioLanguage(s.audioLanguage.ifEmpty { phone }.takeIf { it.isNotEmpty() })
            .setPreferredTextLanguage(s.subtitleLanguage.ifEmpty { phone }.takeIf { it.isNotEmpty() })
            .build()

    /** The speed a file starts at (1.0 normal), within what the player offers. */
    fun speed(s: Settings): Float = (s.playbackSpeed.coerceIn(25, 300)) / 100f

    /** How far a skip (double tap, the buttons, the notification's) goes. */
    fun seekMs(s: Settings): Long = s.seekSeconds.coerceIn(5, 60) * 1000L

    /** The subtitles' size: [base] (the player's small, normal or large) times the setting's percent. */
    fun subtitleSize(base: Float, s: Settings): Float = base * s.subtitleSize.coerceIn(50, 250) / 100f

    /** The subtitles' look: their colour, on a dark box or outlined. */
    @OptIn(UnstableApi::class)
    fun captionStyle(s: Settings): CaptionStyleCompat {
        val fg = s.subtitleColor.argb.toInt()
        return if (s.subtitleBox) {
            CaptionStyleCompat(fg, BOX, android.graphics.Color.TRANSPARENT, CaptionStyleCompat.EDGE_TYPE_NONE, android.graphics.Color.BLACK, Typeface.DEFAULT)
        } else {
            CaptionStyleCompat(
                fg, android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT, CaptionStyleCompat.EDGE_TYPE_OUTLINE,
                android.graphics.Color.BLACK, Typeface.DEFAULT,
            )
        }
    }

    private const val BOX = 0xB3000000.toInt()

    /** Seek steps offered in Settings (seconds). */
    val SEEK_STEPS = listOf(5, 10, 15, 30)

    /** Starting speeds offered (percent). */
    val SPEEDS = listOf(50, 75, 100, 125, 150, 175, 200)

    /** Subtitle sizes offered (percent of normal). */
    val SUBTITLE_SIZES = listOf(75, 100, 125, 150, 200)
}
