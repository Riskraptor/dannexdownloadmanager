package ke.co.kavangi.dannex.browser

/** What is known of one page: what it holds, and how much the shield stopped in it. */
class PageRecord(clock: () -> Long = System::currentTimeMillis) {
    val finds = PageFinds(clock)

    @Volatile
    var stopped = 0
        private set

    fun stop() {
        synchronized(this) { stopped++ }
    }
}

/**
 * One tab's pages, as their requests come in. A new page's requests begin before the web view
 * says that it has started, and the old page still shows then; or what was asked for turns out to
 * be a download, and the old page stays. So from the moment a page is asked for, what is seen is
 * written down for both, and the new page's own record is taken up once it starts.
 */
class PageRecords(private val clock: () -> Long = System::currentTimeMillis) {
    /** The page showing. */
    @Volatile
    var now = PageRecord(clock)
        private set

    @Volatile
    private var next: PageRecord? = null

    /** The address requests belong to: the page asked for, once it is, else the one showing. */
    @Volatile
    var page = ""
        private set

    @Volatile
    private var showing = ""

    /** What the web view asked for the last page (or file) with. */
    private var sent: Pair<String, Map<String, String>> = "" to emptyMap()

    /** The page [url] is asked for, with [headers]. */
    @Synchronized
    fun asked(url: String, headers: Map<String, String> = emptyMap()) {
        next = PageRecord(clock)
        page = url
        sent = url to PageFinds.sent(headers)
    }

    /** What the web view itself sent when it asked for [url], as far as a later request needs it. */
    @Synchronized
    fun sentFor(url: String): Map<String, String> = if (sent.first == url) sent.second else emptyMap()

    /** The page [url] shows (its address may be another than the one asked for: sites send on). */
    @Synchronized
    fun started(url: String) {
        now = next ?: PageRecord(clock)
        next = null
        page = url
        showing = url
    }

    /** What was asked for didn't become a page (a download, an app's link): the old one stays. */
    @Synchronized
    fun dropped() {
        next = null
        page = showing
    }

    /**
     * The page went on to [url] by itself, without loading (its script changed the address): what
     * is found counts anew. False when it is the same page still.
     */
    @Synchronized
    fun moved(url: String): Boolean {
        if (next != null || url.substringBefore('#') == showing.substringBefore('#')) return false
        now = PageRecord(clock)
        page = url
        showing = url
        return true
    }

    /** The parts asked for lately, as far as it takes to tell them from the page. */
    private val parts = object : LinkedHashMap<String, Unit>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Unit>?) = size > 500
    }

    /**
     * Whether [url], which failed, is the page itself (the one asked for, or where its site sent
     * on to) and not a part of one.
     */
    @Synchronized
    fun isPage(url: String): Boolean = Address.samePage(url, page) || (next != null && url !in parts)

    /** A request for [url] with [headers]. True when the list of the page showing changed. */
    fun request(url: String, headers: Map<String, String>, title: String?): Boolean {
        synchronized(this) { parts[url] = Unit }
        next?.finds?.request(url, headers, title)
        return now.finds.request(url, headers, title)
    }

    fun stopped() {
        next?.stop()
        now.stop()
    }
}
