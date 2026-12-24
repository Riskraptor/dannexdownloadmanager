package ke.co.kavangi.dannex.browser

import android.content.ComponentCallbacks2
import android.content.Context
import android.content.MutableContextWrapper
import android.content.res.Configuration
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.WebChromeClient
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Dannex's browser: its tabs, kept for as long as the app runs whatever screen shows, and what
 * the screens do with them. Its state is Compose's, written on the main thread only.
 *
 * At most [LIVE] pages are alive at once: the ones looked at longest ago are let go, with their
 * way back and their place kept, and come back when they are chosen.
 */
@Stable
class Browser(
    val context: Context,
    /** The app's own scope: what must finish though the screen goes. */
    internal val scope: CoroutineScope,
    val settings: BrowserSettingsStore,
    val db: BrowserDb,
    val shield: Shield,
    http: () -> OkHttpClient,
    private val online: () -> Boolean = { true },
    private val unmetered: () -> Boolean = { true },
    /** What the rest of the app knows of sites goes too: what was kept since then, and (true) what sites keep here. */
    internal val forgotten: (since: Long, sitesToo: Boolean) -> Unit = { _, _ -> },
) : ComponentCallbacks2 {
    internal val main = MainScope()
    private val store = TabStore(File(context.filesDir, "browser/tabs.json"))
    val sites = Sites(db.sites(), scope)
    val pictures = PagePictures(File(context.cacheDir, "browser/tabs"), File(context.filesDir, "browser/icons"), scope)
    val look = FileLook(http)
    val thumbs = Thumbs(http)
    internal val figures = ShieldFigures()
    internal val made = MadeFile.folder(context.cacheDir)
    private val agent by lazy { runCatching { android.webkit.WebSettings.getDefaultUserAgent(context) }.getOrDefault("") }

    /** Every tab, the private ones among them, in the order they are shown. */
    val tabs = mutableStateListOf<Tab>()
    var current by mutableStateOf<Tab?>(null)
        private set

    /** The tabs of the last time are read. */
    var ready by mutableStateOf(false)
        private set

    /** Tabs of the last time, newest first: the start page's "Continue". */
    var before by mutableStateOf<List<Tab>>(emptyList())
        private set

    /** Closed tabs, newest first. */
    val closed = mutableStateListOf<TabRecord>()

    /** What the person is asked, the first one shown. */
    val asks = mutableStateListOf<BrowserAsk>()

    /** A short message for the screen to show: its text, an action on it. */
    var say by mutableStateOf<Said?>(null)

    /** A page's video over the whole screen, with how to leave it. */
    var whole by mutableStateOf<Whole?>(null)
        internal set

    /** The phone's web view is missing or switched off: no page can show. */
    var noWebView by mutableStateOf(false)
        private set

    /** The app shows itself dark: pages with a dark look of their own follow it. */
    var dark = false

    private var nextId = 1L
    private var saving: Job? = null
    private var host: ViewGroup? = null

    data class Whole(val tab: Tab, val view: View, val done: WebChromeClient.CustomViewCallback?)

    /** [what] in a plain word, for the screen's own texts; [undo]: what its action does (takes it back, or goes there). */
    data class Said(val what: What, val about: String = "", val undo: (() -> Unit)? = null, val id: Long = System.nanoTime()) {
        enum class What { CLOSED, CLOSED_ALL, NO_APP, NOTHING_THERE, BROKEN_FILE, OPENED_BEHIND }
    }

    init {
        context.applicationContext.registerComponentCallbacks(this)
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStop(owner: LifecycleOwner) = write(at = 0)
        })
        load()
        shield.start(unmetered)
        Privates.workers(this)
    }

    // ---- over a restart ------------------------------------------------------------------------

    private fun load() = main.launch {
        val s = withContext(Dispatchers.IO) {
            val s = settings.current()
            // Nothing is being given yet: what is there was left by an app that was stopped.
            made.deleteRecursively()
            // The list that tells sites apart is read now, not while a page waits for it.
            Address.site("https://example.org/")
            if (s.history && s.historyDays > 0) db.history().clearBefore(System.currentTimeMillis() - TimeUnit.DAYS.toMillis(s.historyDays.toLong()))
            db.stopped().forget(figures.today() - 30)
            s
        }
        val kept = withContext(Dispatchers.IO) { store.read() }
        if (s.forgetSites) Privates.clearSites()
        Privates.clearLeft()
        nextId = maxOf(nextId, (kept.tabs + kept.closed).maxOfOrNull { it.id + 1 } ?: 1)
        if (s.keepTabs) {
            val back = kept.tabs.filter { it.url.isNotEmpty() }.map { Tab(it.id, false, it.parent, it.url, it.title, it.at) }
            // A tab opened meanwhile (a link from another app) stays after them.
            tabs.addAll(0, back)
            closed.addAll(kept.closed)
            before = back.sortedByDescending { it.at }
            // Away for a moment only (the phone needed the room): right where the person was.
            val last = back.firstOrNull { it.id == kept.current }
            if (current == null && last != null && System.currentTimeMillis() - last.at < SAME_VISIT_MS) select(last)
        }
        if (current == null) select(blank())
        ready = true
        withContext(Dispatchers.IO) { pictures.keepOnly(tabs.map { it.id }.toSet()) }
    }

    /** Writes the tabs down, [at] milliseconds from now (what changes meanwhile goes with it). */
    internal fun write(at: Long = 800) {
        if (!ready) return
        saving?.cancel()
        saving = scope.launch {
            delay(at)
            val r = withContext(Dispatchers.Main) {
                TabsRecord(tabs.filter { !it.isPrivate && it.url.isNotEmpty() }.map { it.record() }, current?.takeIf { !it.isPrivate }?.id, closed.toList())
            }
            withContext(Dispatchers.IO) { store.write(if (settings.flow.value.keepTabs) r else TabsRecord()) }
            writeFigures()
        }
    }

    internal suspend fun writeFigures() {
        val n = figures.take()
        if (n > 0) withContext(Dispatchers.IO) { db.stopped().add(figures.today(), n) }
    }

    /** Today, as history counts its days. */
    fun today(): Long = figures.today()

    /** Ads and trackers stopped in the last seven days. */
    fun week(): Flow<Int> = db.stopped().since(figures.today() - 7)

    // ---- tabs ----------------------------------------------------------------------------------

    internal fun blank(isPrivate: Boolean = false, parent: Long? = null) =
        Tab(nextId++, isPrivate, parent, at = System.currentTimeMillis()).also { tabs.add(TabOrder.place(parent, tabs.map { t -> t.id to t.parent }), it) }

    /**
     * Opens [url] (empty: the start page) in a tab of its own; [behind]: the person stays where
     * they are. A start page already open is used rather than another one made.
     */
    fun open(url: String = "", isPrivate: Boolean = false, behind: Boolean = false, from: Tab? = null): Tab {
        val now = current
        val t = when {
            !behind && now != null && now.isStart && now.isPrivate == isPrivate -> now
            url.isEmpty() -> tabs.firstOrNull { it.isStart && it.isPrivate == isPrivate } ?: blank(isPrivate, from?.id)
            else -> blank(isPrivate, from?.id)
        }
        if (url.isNotEmpty()) {
            t.url = url
            if (!behind) t.kept = null
        }
        if (behind) say = Said(Said.What.OPENED_BEHIND, Address.shown(url), undo = { select(t) }) else select(t)
        if (!behind && url.isNotEmpty()) go(t, url)
        write()
        return t
    }

    fun select(t: Tab) {
        val was = current
        if (was === t) return
        if (was != null && host != null) take(was)
        t.at = System.currentTimeMillis()
        current = t
        write()
    }

    fun close(t: Tab, quiet: Boolean = false) {
        val at = tabs.indexOf(t)
        if (at < 0) return
        val same = tabs.filter { it.isPrivate == t.isPrivate }
        val next = TabOrder.after(t.id, t.parent, same.map { it.id })
        asks.filter { it.tab === t }.forEach(::dismiss)
        if (whole?.tab === t) leaveWhole()
        // What it was, for Undo: the page itself is let go, its way back kept.
        keepState(t)
        let(t)
        tabs.remove(t)
        pictures.forget(t.id)
        if (!t.isPrivate && t.url.isNotEmpty()) {
            remember(t.record())
        }
        before = before - t
        if (current === t) {
            current = null
            select(tabs.firstOrNull { it.id == next } ?: tabs.lastOrNull { !it.isPrivate && it.isStart } ?: blank())
        }
        if (t.isPrivate && tabs.none { it.isPrivate }) {
            Privates.clear()
            sites.forgetPrivate()
        }
        if (!quiet && t.url.isNotEmpty()) {
            say = Said(Said.What.CLOSED, t.title.ifBlank { Address.shown(t.url) }, undo = {
                closed.removeAll { it.id == t.id }
                tabs.add(at.coerceIn(0, tabs.size), t)
                select(t)
            })
        }
        write()
    }

    /** A page that was closed, to be opened again. */
    private fun remember(r: TabRecord) {
        closed.add(0, r)
        while (closed.size > TabStore.MAX_CLOSED) closed.removeAt(closed.lastIndex)
    }

    /** Closes every tab of a kind; private ones leave nothing behind. */
    fun closeAll(isPrivate: Boolean) {
        val gone = tabs.filter { it.isPrivate == isPrivate }
        val order = tabs.toList()
        gone.forEach { close(it, quiet = true) }
        val left = gone.filter { it.url.isNotEmpty() }
        if (!isPrivate && left.isNotEmpty()) {
            say = Said(Said.What.CLOSED_ALL, left.size.toString(), undo = {
                closed.removeAll { c -> left.any { it.id == c.id } }
                val fresh = tabs.filter { it !in order && !it.isStart }
                tabs.clear()
                tabs.addAll(order.filter { it in left || it.isPrivate } + fresh)
                select(left.maxBy { it.at })
            })
        }
    }

    /** The tab closed last (or [record]) again, at its page. */
    fun reopen(record: TabRecord? = closed.firstOrNull()) {
        if (record == null) return
        closed.remove(record)
        open(record.url).title = record.title
    }

    // ---- going places ----------------------------------------------------------------------------

    /** Opens what was typed in the address field. */
    fun typed(text: String, t: Tab = current ?: blank()) {
        val meant = Address.meant(text, settings.flow.value.engine) ?: return
        t.guessed = meant.url.takeIf { (meant as? Meant.Page)?.guessed == true }
        go(t, meant.url)
    }

    fun go(t: Tab, url: String) {
        if (!Address.isWeb(url)) return
        t.failure = null
        t.url = url
        t.kept = null
        t.loading = true
        t.progress = 5
        t.heldWindow = false
        t.heldFile = false
        t.pushes.opened(now())
        if (t.guessed != url) t.guessed = null
        web(t)?.loadUrl(url)
    }

    fun reload(t: Tab) {
        val f = t.failure
        if (f != null) return go(t, f.url)
        t.pushes.opened(now())
        web(t)?.reload()
    }

    /** The page without `https://`, after it didn't answer with it (only when it was typed without). */
    fun tryOpen(t: Tab) = go(t, "http://" + (t.failure?.url ?: t.url).substringAfter("://"))

    fun stop(t: Tab) {
        t.web?.stopLoading()
        t.loading = false
    }

    /** One page back; from a tab's first page to the start page, or the tab that opened it. False when there is nowhere. */
    fun back(t: Tab): Boolean {
        val w = t.web
        when {
            whole != null -> leaveWhole()
            t.finding != null -> find(t, null)
            uncover(t) -> Unit
            w?.canGoBack() == true -> {
                t.failure = null
                w.goBack()
            }
            t.isStart -> return false
            t.parent != null && tabs.any { it.id == t.parent } -> close(t, quiet = true)
            else -> home(t)
        }
        return true
    }

    /**
     * What didn't open never took the page's place (a certificate was refused): the page it was
     * opened from is there still, and shows again. False when there is none.
     */
    private fun uncover(t: Tab): Boolean {
        val f = t.failure ?: return false
        val w = t.web ?: return false
        val under = runCatching { w.copyBackForwardList().currentItem }.getOrNull()?.url ?: return false
        if (!Address.isWeb(under) || Address.samePage(under, f.url)) return false
        t.failure = null
        t.url = under
        t.title = w.title?.takeIf { it != under }.orEmpty()
        t.icon = t.host?.let { pictures.iconNow(it) }
        t.records.dropped()
        tell(t)
        write()
        return true
    }

    fun forward(t: Tab) {
        val w = t.web?.takeIf { it.canGoForward() } ?: return
        t.failure = null
        w.goForward()
    }

    /** The start page in this tab; its page goes to the closed ones. */
    fun home(t: Tab) {
        if (t.isStart) return
        if (!t.isPrivate) remember(TabRecord(nextId++, t.url, t.title, null, t.at))
        let(t)
        pictures.forget(t.id)
        t.kept = null
        t.url = ""
        t.title = ""
        t.icon = null
        t.picture = null
        t.failure = null
        t.loading = false
        t.finds = emptyList()
        t.stopped = 0
        t.canGoBack = false
        t.canGoForward = false
        write()
    }

    // ---- the web views -----------------------------------------------------------------------------

    /** [t]'s web view, made now if it has none; null when this phone has no web view at all. */
    internal fun web(t: Tab, context: Context? = null): PageView? {
        t.web?.let { return it }
        val w = runCatching { PageView(MutableContextWrapper(Pages.themed(context ?: this.context, dark))) }.getOrElse {
            // Switched off, missing, or being updated this moment.
            Log.w(TAG, "no web view: ${it.javaClass.simpleName}")
            noWebView = true
            return null
        }
        noWebView = false
        Pages.prepare(this, t, w, agent)
        t.web = w
        shed()
        return w
    }

    /** Shows [t]'s page in [into]: its web view moves there, and opens what it should show. */
    fun show(t: Tab, into: ViewGroup): Boolean {
        host = into
        val fresh = t.web == null
        val w = web(t, into.context) ?: return false
        w.window.baseContext = Pages.themed(into.context, dark)
        (w.parent as? ViewGroup)?.takeIf { it !== into }?.removeView(w)
        if (w.parent == null) {
            into.removeAllViews()
            into.addView(w, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        }
        w.onResume()
        t.at = System.currentTimeMillis()
        if (fresh && !t.fresh) {
            val kept = t.kept
            t.kept = null
            t.pushes.opened(now())
            if (kept == null || w.restoreState(kept) == null) if (t.url.isNotEmpty() && t.failure == null) w.loadUrl(t.url)
        }
        // Files it gave while nobody looked are asked about now.
        lookedAt(t)
        return true
    }

    /** The screen [from] goes (or shows another tab): the page stays alive, in no window. */
    fun hide(t: Tab, from: ViewGroup) {
        val w = t.web ?: return
        // Another screen has it already (a turned phone's new one): it is theirs.
        if (w.parent !== from) return
        from.removeView(w)
        w.onPause()
        w.window.baseContext = Pages.themed(context, dark)
        if (host === from) host = null
    }

    /** A picture of [t] for the tabs' grid, taken while it shows. */
    fun take(t: Tab) {
        val w = t.web ?: return
        if (t.isStart || t.failure != null || w.width <= 0 || w.parent == null) return
        pictures.take(t, w)
    }

    private fun keepState(t: Tab) {
        val w = t.web ?: return
        if (t.isStart) return
        t.kept = Bundle().takeIf { w.saveState(it) != null }
    }

    /** Lets [t]'s web view go. */
    internal fun let(t: Tab) {
        val w = t.web ?: return
        t.web = null
        t.speaker = null
        cutOff(t)
        (w.parent as? ViewGroup)?.removeView(w)
        w.onScroll = null
        w.stopLoading()
        w.webChromeClient = null
        w.destroy()
    }

    /** More pages alive than the phone should hold: the ones looked at longest ago are let go. */
    private fun shed(most: Int = LIVE) {
        val live = tabs.filter { it.web != null && it !== current && it.web?.parent == null }.sortedByDescending { it.at }
        for (t in live.drop((most - 1).coerceAtLeast(0))) {
            // A file the page is still giving, or a form just sent, isn't cut off.
            if ((t.loading || giving(t)) && most > 1) continue
            keepState(t)
            let(t)
        }
    }

    override fun onTrimMemory(level: Int) {
        @Suppress("DEPRECATION")
        if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND || level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL) main.launch { shed(1) }
    }

    override fun onConfigurationChanged(newConfig: Configuration) = Unit

    @Deprecated("Deprecated in Java")
    override fun onLowMemory() = shed(1)

    // ---- in a page -----------------------------------------------------------------------------------

    /** Looks for [words] in the page; null ends the search. */
    fun find(t: Tab, words: String?) {
        val w = t.web ?: return
        if (words == null) {
            w.clearMatches()
            t.finding = null
        } else {
            t.finding = Finding(words, done = words.isEmpty())
            if (words.isEmpty()) w.clearMatches() else w.findAllAsync(words)
        }
    }

    fun findNext(t: Tab, forward: Boolean) {
        t.web?.findNext(forward)
    }

    /** Asks for the site's desktop pages, or its phone ones, from now on. */
    fun desktop(t: Tab, on: Boolean) {
        sites.change(Address.site(t.url), t.isPrivate) { it.copy(desktop = on) }
        t.web?.let {
            Pages.agent(this, t, it, agent)
            reload(t)
        }
    }

    /** The letters' size on this site ([percent]; 0: as everywhere). */
    fun textSize(t: Tab, percent: Int) {
        sites.change(Address.site(t.url), t.isPrivate) { it.copy(textSize = percent) }
        t.web?.settings?.textZoom = sizeFor(t)
    }

    fun sizeFor(t: Tab): Int = sites.of(Address.site(t.url), t.isPrivate).textSize.takeIf { it > 0 } ?: settings.flow.value.textSize

    /** Puts the shield down for this site, or up again; the page is loaded anew. */
    fun shieldHere(t: Tab, up: Boolean) {
        sites.change(Address.site(t.url), t.isPrivate) { it.copy(shieldDown = !up) }
        reload(t)
    }

    fun shieldUp(t: Tab, page: String = t.url): Boolean =
        settings.flow.value.shield && shield.state.value == Shield.State.UP && !sites.of(Address.site(page), t.isPrivate).shieldDown

    /** The same for a page's own background worker, which belongs to a site and to no tab. */
    internal fun shieldFor(page: String): Boolean =
        settings.flow.value.shield && shield.state.value == Shield.State.UP && !sites.of(Address.site(page), false).shieldDown

    fun allowWindows(t: Tab) {
        sites.change(Address.site(t.url), t.isPrivate) { it.copy(popups = true) }
        t.heldWindow = false
    }

    /** [t]'s page asks nothing more until another one opens. */
    fun mute(t: Tab) {
        t.muted = true
    }

    internal fun offline(): Boolean = !online()

    fun ask(a: BrowserAsk) {
        asks.add(a)
    }

    /** [a] is over: answered already, or put away. */
    fun dismiss(a: BrowserAsk) {
        asks.remove(a)
        a.dismissed()
    }

    fun leaveWhole() {
        val w = whole ?: return
        whole = null
        (w.view.parent as? ViewGroup)?.removeView(w.view)
        w.done?.onCustomViewHidden()
    }

    /** Does [work] though the screen that asked for it goes meanwhile. */
    fun later(work: suspend () -> Unit) {
        scope.launch { work() }
    }

    internal fun now() = SystemClock.uptimeMillis()

    companion object {
        internal const val TAG = "DDM.Browser"
        private const val LIVE = 4
        private val SAME_VISIT_MS = TimeUnit.MINUTES.toMillis(30)
    }
}
