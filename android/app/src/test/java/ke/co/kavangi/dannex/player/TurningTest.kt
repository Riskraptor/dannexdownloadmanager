package ke.co.kavangi.dannex.player

import android.content.pm.ActivityInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The player follows the phone unless the person (or their "wide videos" choice) holds a turn. */
class TurningTest {

    @Test
    fun followingRespectsThePhonesRotationLock() {
        // `user`: the phone's auto-rotate and rotation lock decide; never a sensor-only mode.
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_USER, Turning.requested(Turn.FOLLOW))
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT, Turning.requested(Turn.PORTRAIT))
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE, Turning.requested(Turn.LANDSCAPE))
        for (t in Turn.entries) {
            val o = Turning.requested(t)
            assertTrue(
                "$t must not ignore the lock",
                o != ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE && o != ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT &&
                    o != ActivityInfo.SCREEN_ORIENTATION_SENSOR && o != ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR,
            )
        }
    }

    @Test
    fun theRotateButtonTurnsAndHoldsThenFollowsAgain() {
        // Upright, following: one tap holds it sideways; a second goes back to the phone.
        val held = Turning.tapped(Turn.FOLLOW, showsLandscape = false)
        assertEquals(Turn.LANDSCAPE, held)
        assertTrue(held.held)
        assertEquals(Turn.FOLLOW, Turning.tapped(held, showsLandscape = true))
        // Sideways, following: one tap holds it upright.
        assertEquals(Turn.PORTRAIT, Turning.tapped(Turn.FOLLOW, showsLandscape = true))
        assertEquals(Turn.FOLLOW, Turning.tapped(Turn.PORTRAIT, showsLandscape = false))
        assertFalse(Turn.FOLLOW.held)
    }

    @Test
    fun aWideVideoNeverTurnsThePlayerByDefault() {
        assertEquals(Turn.FOLLOW, wide(wideInLandscape = false))
        assertEquals(Turn.FOLLOW, Turning.forVideo(Turn.FOLLOW, false, 3840, 1600, decided = false, inPip = false, showsLandscape = false))
    }

    @Test
    fun wideVideosOpenInLandscapeWhenChosenOncePerItem() {
        assertEquals(Turn.LANDSCAPE, wide(wideInLandscape = true))
        // Once each, at its first size: turned back by the person, or a stream changing quality, never turns it again.
        assertEquals(Turn.FOLLOW, wide(wideInLandscape = true, decided = true))
        // Never in picture-in-picture, nor when sideways already.
        assertEquals(Turn.FOLLOW, wide(wideInLandscape = true, inPip = true))
        assertEquals(Turn.FOLLOW, wide(wideInLandscape = true, showsLandscape = true))
        // Never over what the person holds.
        assertEquals(Turn.PORTRAIT, wide(wideInLandscape = true, turn = Turn.PORTRAIT))
        assertEquals(Turn.LANDSCAPE, wide(wideInLandscape = true, turn = Turn.LANDSCAPE))
    }

    @Test
    fun onlyAWideEnoughPictureCounts() {
        assertTrue(Turning.isWide(1920, 1080))
        assertFalse(Turning.isWide(1080, 1920)) // upright phone video
        assertFalse(Turning.isWide(1000, 1000)) // square
        assertFalse(Turning.isWide(1100, 1000)) // just under 1.15
        assertFalse(Turning.isWide(0, 0)) // size not known yet
        val upright = Turning.forVideo(Turn.FOLLOW, true, 1080, 1920, decided = false, inPip = false, showsLandscape = false)
        assertEquals(Turn.FOLLOW, upright)
        val unknown = Turning.forVideo(Turn.FOLLOW, true, 0, 0, decided = false, inPip = false, showsLandscape = false)
        assertEquals(Turn.FOLLOW, unknown)
    }

    @Test
    fun aSavedTurnReadsBack() {
        for (t in Turn.entries) assertEquals(t, Turning.of(t.name))
        assertEquals(Turn.FOLLOW, Turning.of(null))
        assertEquals(Turn.FOLLOW, Turning.of("SIDEWAYS"))
    }

    private fun wide(
        wideInLandscape: Boolean,
        turn: Turn = Turn.FOLLOW,
        decided: Boolean = false,
        inPip: Boolean = false,
        showsLandscape: Boolean = false,
    ) = Turning.forVideo(turn, wideInLandscape, 1920, 1080, decided, inPip, showsLandscape)
}
