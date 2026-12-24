package ke.co.kavangi.dannex.browser

import android.graphics.Bitmap
import android.net.http.SslCertificate
import android.os.Bundle
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Why a page doesn't show. */
enum class Trouble {
    /** The phone has no connection. */
    OFFLINE,

    /** No site has that name. */
    NO_SITE,

    /** The site doesn't answer. */
    NO_ANSWER,

    /** Its certificate isn't good: nothing is sent to it, and there is no way past. */
    NOT_SAFE,

    /** The page's own process was stopped by the phone (its memory was needed). */
    STOPPED,

    /** Anything else, [Failure.detail] says what. */
    OTHER,
}

/** A page that didn't open: its address, why, and the system's own words for it. */
data class Failure(val url: String, val why: Trouble, val detail: String? = null, val certificate: SslCertificate? = null, val problem: CertProblem? = null)

/** How the page is connected, for the lock in the bar. */
enum class Lock { SECURE, OPEN, BROKEN }

/**
 * A tab: what it shows, in Compose's state, read and written on the main thread only (its
 * [records] aside). It outlives the screens: its web view is kept by [Browser], in no window
 * while the person is elsewhere in the app.
 */
@Stable
class Tab(val id: Long, val isPrivate: Boolean, val parent: Long? = null, url: String = "", title: String = "", at: Long = 0) {
    /** The address in the bar: the page showing, or the one being opened; empty: the start page. */
    var url by mutableStateOf(url)
        internal set
    var title by mutableStateOf(title)
        internal set

    /** When it was last looked at. */
    var at by mutableLongStateOf(at)
        internal set
    var loading by mutableStateOf(false)
        internal set
    var progress by mutableIntStateOf(0)
        internal set
    var canGoBack by mutableStateOf(false)
        internal set
    var canGoForward by mutableStateOf(false)
        internal set
    var icon by mutableStateOf<Bitmap?>(null)
        internal set

    /** Its page, small, for the tabs' grid. */
    var picture by mutableStateOf<Bitmap?>(null)
        internal set
    var failure by mutableStateOf<Failure?>(null)
        internal set

    /** What the page holds that can be saved. */
    var finds by mutableStateOf<List<Find>>(emptyList())
        internal set

    /** The page plays protected video. */
    var locked by mutableStateOf(false)
        internal set

    /** The page gives its player the video in pieces. */
    var pieces by mutableStateOf(false)
        internal set

    /** Ads and trackers stopped on this page. */
    var stopped by mutableIntStateOf(0)
        internal set

    /** The site wanted to open a window by itself, and was held back. */
    var heldWindow by mutableStateOf(false)
        internal set

    /** The page went on giving files by itself, and was held back ([Pushes]). */
    var heldFile by mutableStateOf(false)
        internal set

    /** The page is shorter than the screen: it is laid out between the bars. */
    var short by mutableStateOf(false)
        internal set

    /** Find in page: the words, and which of how many matches shows; null when it is closed. */
    var finding by mutableStateOf<Finding?>(null)
        internal set

    val isStart: Boolean get() = url.isEmpty()
    val host: String? get() = Address.host(url)
    val lock: Lock
        get() = when {
            failure?.why == Trouble.NOT_SAFE -> Lock.BROKEN
            Address.isSecure(url) -> Lock.SECURE
            else -> Lock.OPEN
        }

    /** What is seen of its pages (the web view's own threads write here too). */
    internal val records = PageRecords()

    /** Its web view while it is alive; it is made when the tab is first shown. */
    internal var web: PageView? = null

    /** Where it was when its web view was let go (its whole way back, the place in the page). */
    internal var kept: Bundle? = null

    /** The names the page gave files it made itself. */
    internal val names = object : LinkedHashMap<String, String>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, String>?) = size > 50
    }

    /** The last address a form was sent to: a download from there can't be asked for again. */
    @Volatile
    internal var posted: String? = null

    /** When a finger last touched the page. */
    @Volatile
    internal var touchedAt = 0L

    /** When its page may ask to save a file. */
    internal val pushes = Pushes()

    /** Says something to Dannex's script in the page showing (on the main thread); null until that script has spoken. */
    @Volatile
    internal var speaker: ((String) -> Unit)? = null

    /** The address was typed without `https://`: the page may be tried without it. */
    internal var guessed: String? = null

    /** A window a page opened, which hasn't shown a page of its own yet. */
    internal var fresh = false

    /** What was seen of the page is about to be put in its state. */
    internal val telling = java.util.concurrent.atomic.AtomicBoolean()

    /** How many times this page asked something in a row (an alert after another). */
    internal var dialogs = 0
    internal var muted = false

    fun record() = TabRecord(id, url, title, parent, at)
}

data class Finding(val words: String = "", val at: Int = 0, val of: Int = 0, val done: Boolean = true)
