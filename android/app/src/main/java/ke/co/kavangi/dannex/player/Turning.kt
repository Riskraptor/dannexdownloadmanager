package ke.co.kavangi.dannex.player

import android.content.pm.ActivityInfo

/**
 * How the player's screen turns: with the phone ([FOLLOW]: its auto-rotate and rotation lock
 * decide), or held upright or sideways by the person's rotate button (or, when they chose so, by a
 * wide video).
 */
enum class Turn {
    FOLLOW,
    PORTRAIT,
    LANDSCAPE,
    ;

    val held get() = this != FOLLOW
}

/** The player's orientation decisions, apart from the activity (unit-tested). */
object Turning {
    /** A video wider than this times its height is a wide one. */
    const val WIDE = 1.15f

    /**
     * What the activity asks Android for. Following uses `user`: the phone's own choice, its
     * rotation lock respected and upside-down only where the phone allows it (`fullUser` would
     * turn upside-down on every phone with auto-rotate on). Held uses `userPortrait` /
     * `userLandscape`: that orientation whatever the lock, flipped end over end by the sensor
     * only while auto-rotate is on.
     */
    fun requested(turn: Turn): Int = when (turn) {
        Turn.FOLLOW -> ActivityInfo.SCREEN_ORIENTATION_USER
        Turn.PORTRAIT -> ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT
        Turn.LANDSCAPE -> ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE
    }

    /** The rotate button: following turns to the other orientation and holds it; held goes back to following. */
    fun tapped(turn: Turn, showsLandscape: Boolean): Turn = when {
        turn.held -> Turn.FOLLOW
        showsLandscape -> Turn.PORTRAIT
        else -> Turn.LANDSCAPE
    }

    fun isWide(width: Int, height: Int): Boolean = width > 0 && height > 0 && width > height * WIDE

    /**
     * A video's size became known: the turn it plays with. Only "Wide videos open in landscape"
     * ([wideInLandscape], off by default) turns the player by itself, and then only at an item's
     * first known size ([decided] once it was seen: a stream changing its quality later, or the
     * person turning it back, never turns it again), never in picture-in-picture, never over a
     * turn the person holds, never when the screen is sideways already.
     */
    fun forVideo(
        turn: Turn,
        wideInLandscape: Boolean,
        width: Int,
        height: Int,
        decided: Boolean,
        inPip: Boolean,
        showsLandscape: Boolean,
    ): Turn =
        if (wideInLandscape && turn == Turn.FOLLOW && !decided && !inPip && !showsLandscape && isWide(width, height)) {
            Turn.LANDSCAPE
        } else {
            turn
        }

    /** A saved turn read back (an unknown or missing one follows the phone). */
    fun of(name: String?): Turn = Turn.entries.firstOrNull { it.name == name } ?: Turn.FOLLOW
}
