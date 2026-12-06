package ke.co.kavangi.dannex.ui.theme

import android.app.Application
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.media3.common.TrackSelectionParameters
import androidx.media3.ui.CaptionStyleCompat
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.core.AppLanguage
import ke.co.kavangi.dannex.data.Accent
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.SubtitleColor
import ke.co.kavangi.dannex.player.PlayerPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.math.max
import kotlin.math.min

/** Settings → Appearance and Player as they reach the screen and the player. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class LookSettingsTest {
    private fun contrast(a: Color, b: Color): Double {
        val la = a.luminance() + 0.05
        val lb = b.luminance() + 0.05
        return (max(la, lb) / min(la, lb)).toDouble()
    }

    @Test
    fun every_accent_reads_on_its_card_and_its_buttons_words_read_on_it() {
        for (base in listOf(LightColors, DarkColors)) {
            for (a in Accent.entries) {
                val c = withAccent(base, a)
                val theme = if (base.dark) "dark" else "light"
                assertTrue("$a on the $theme card: ${contrast(c.accent, c.card)}", contrast(c.accent, c.card) >= 4.5)
                assertTrue("words on $a in $theme: ${contrast(c.onAccent, c.accent)}", contrast(c.onAccent, c.accent) >= 4.5)
                // Only the accent changes: the rest of the theme is its own.
                assertEquals(base.copy(accent = c.accent, onAccent = c.onAccent, accentSoft = c.accentSoft), c)
            }
            assertEquals(base, withAccent(base, Accent.BLUE))
        }
    }

    @Test
    fun languages_are_named_in_themselves_english_first() {
        assertEquals("Deutsch", AppLanguage.nameOf("de"))
        assertEquals("English", AppLanguage.nameOf("en"))
        assertEquals("Français", AppLanguage.nameOf("fr"))
        val all = AppLanguage.available(ApplicationProvider.getApplicationContext())
        assertEquals("en", all.first())
        assertTrue("German and Arabic are offered: $all", all.containsAll(listOf("de", "ar")))
        assertEquals(all.distinct(), all)
    }

    @Test
    fun the_player_starts_as_settings_say() {
        val s = Settings(playbackSpeed = 125, seekSeconds = 30, subtitleSize = 150, audioLanguage = "fr", subtitleLanguage = "")
        assertEquals(1.25f, PlayerPrefs.speed(s))
        assertEquals(30_000L, PlayerPrefs.seekMs(s))
        assertEquals(30f, PlayerPrefs.subtitleSize(20f, s))
        // Out of range from an old or edited file: within what the player offers.
        assertEquals(3f, PlayerPrefs.speed(s.copy(playbackSpeed = 400)))
        assertEquals(5_000L, PlayerPrefs.seekMs(s.copy(seekSeconds = 1)))
        // The sound's language as chosen, the subtitles' the phone's.
        val t = PlayerPrefs.tracks(TrackSelectionParameters.DEFAULT, s, phone = "sw")
        assertEquals(listOf("fr"), t.preferredAudioLanguages)
        assertEquals(listOf("sw"), t.preferredTextLanguages)
    }

    @Test
    fun subtitles_are_boxed_or_outlined_in_their_colour() {
        val boxed = PlayerPrefs.captionStyle(Settings(subtitleColor = SubtitleColor.YELLOW, subtitleBox = true))
        assertEquals(SubtitleColor.YELLOW.argb.toInt(), boxed.foregroundColor)
        assertEquals(CaptionStyleCompat.EDGE_TYPE_NONE, boxed.edgeType)
        assertTrue(boxed.backgroundColor != android.graphics.Color.TRANSPARENT)
        val outlined = PlayerPrefs.captionStyle(Settings(subtitleBox = false))
        assertEquals(CaptionStyleCompat.EDGE_TYPE_OUTLINE, outlined.edgeType)
        assertEquals(android.graphics.Color.TRANSPARENT, outlined.backgroundColor)
    }
}
