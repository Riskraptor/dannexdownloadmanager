package ke.co.kavangi.dannex.browser

/**
 * Whether the browser's two bars show over a page: away while the person reads on, back as soon
 * as they go up. Only a finger's scrolling counts: a page that moves itself, or jumps because it
 * got another size, makes nothing come or go. The page keeps its size either way (the bars slide
 * over it), so showing them never scrolls it.
 */
class BarsMotion(
    /** How far down hides them, and how far up brings them back, in pixels. */
    private val down: Int,
    private val up: Int,
) {
    var shown = true
        private set
    private var run = 0
    private var quietUntil = 0L

    /**
     * The page scrolled by [dy] to [y] of [range] (its whole height minus what shows), at [now];
     * [touched]: a finger moved it, or it still runs on from one. True when [shown] changed.
     */
    fun scrolled(dy: Int, y: Int, range: Int, touched: Boolean, now: Long): Boolean {
        if (now < quietUntil || dy == 0) return false
        // At the very top the bars belong there, however the page came to it.
        if (y <= 0) return set(true)
        if (!touched) return false
        // Another direction starts another run.
        if ((dy > 0) != (run > 0)) run = 0
        run += dy
        return when {
            // At the very end they go too: the page's last lines are under them.
            shown && (run >= down || (dy > 0 && y >= range)) -> set(false)
            !shown && -run >= up -> set(true)
            else -> false
        }
    }

    /** The page got another size (the keyboard, a turned phone): its jump isn't a scroll. */
    fun resized(now: Long) {
        quietUntil = now + QUIET_MS
        run = 0
    }

    /** Shown whatever the page does: another page, the field opened. */
    fun show(): Boolean = set(true)

    private fun set(v: Boolean): Boolean {
        run = 0
        if (shown == v) return false
        shown = v
        return true
    }

    companion object {
        const val QUIET_MS = 350L
    }
}
