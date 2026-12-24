package ke.co.kavangi.dannex.browser

/**
 * When a tab's page may ask to save one more file. A person's tap leads to one; what a page gives
 * by itself is asked about one at a time, and not again after it was turned down: a page that
 * gives files in a loop would cover the screen otherwise. Nothing of Android in here.
 */
class Pushes {
    /** When a file was asked about last. */
    private var last = -1L

    /** When the person themselves opened or reloaded the page. */
    private var opened = 0L

    /** The person said no to the last one. */
    private var refused = false

    /** The person lets this page give several. */
    private var allowed = false

    /** The person opened a page at [now]: a file may be what they wanted. */
    fun opened(now: Long) {
        opened = now
    }

    fun refused() {
        refused = true
    }

    fun allow() {
        allowed = true
    }

    /** Another page: what was allowed was the one before. */
    fun another() {
        allowed = false
    }

    /** Whether a file given at [now] is asked about: [waiting] are unanswered, a finger was in the page last at [touched]. */
    fun take(now: Long, touched: Long, waiting: Int): Boolean {
        val yes = waiting < MOST && (maxOf(touched, opened) > last || allowed || (waiting == 0 && !refused))
        if (yes) {
            last = now
            refused = false
        }
        return yes
    }

    private companion object {
        const val MOST = 20
    }
}
