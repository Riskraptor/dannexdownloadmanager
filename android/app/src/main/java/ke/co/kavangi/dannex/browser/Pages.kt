package ke.co.kavangi.dannex.browser

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.ContextThemeWrapper
import android.view.View
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import ke.co.kavangi.dannex.R
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** How a tab's web view is set up: what pages may do, and who listens to them. */
internal object Pages {
    /** The name Dannex's script answers to in pages. */
    private const val BRIDGE = "ddmPage"
    private var script: String? = null

    fun script(context: Context): String = script
        ?: context.resources.openRawResource(R.raw.browser_page).bufferedReader().use { it.readText() }.also { script = it }

    /** The window [base] with the look the app has (pages with a dark look of their own follow it). */
    fun themed(base: Context, dark: Boolean): Context =
        ContextThemeWrapper(base, if (dark) android.R.style.Theme_Material_NoActionBar else android.R.style.Theme_Material_Light_NoActionBar)

    @SuppressLint("SetJavaScriptEnabled", "RequiresFeature")
    fun prepare(b: Browser, t: Tab, w: PageView, own: String) {
        if (t.isPrivate) Privates.take(b, w)
        w.quietKeyboard = t.isPrivate
        w.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            // A page never reads the phone's own files.
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            mediaPlaybackRequiresUserGesture = true
            // New windows are asked for, so that one nobody tapped for can be held back.
            setSupportMultipleWindows(true)
            javaScriptCanOpenWindowsAutomatically = true
            useWideViewPort = true
            loadWithOverviewMode = true
            setSupportZoom(true)
            builtInZoomControls = true
            displayZoomControls = false
            setGeolocationEnabled(true)
            textZoom = b.sizeFor(t)
            // Nothing of a private tab stays in the pages' cache either.
            if (t.isPrivate && !Privates.apart) cacheMode = WebSettings.LOAD_NO_CACHE
        }
        agent(b, t, w, own)
        Privates.cookies(t.isPrivate)?.setAcceptThirdPartyCookies(w, false)
        darken(w, b.settings.flow.value.darkPages)
        // A site can tell which app shows it, and nothing here hides that: the web view names the
        // app in each request (X-Requested-With), the switch against it does nothing any more, and
        // a page that looks for Dannex's script finds it by the name it answers to.
        // Any site may hold what the person wants to save, so the listener is in every page; what
        // comes through it is a stranger's words, and can do no more than PageMessage says.
        if (has(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(w, BRIDGE, setOf("*"), PageBridge(b, t))
            if (has(WebViewFeature.DOCUMENT_START_SCRIPT)) WebViewCompat.addDocumentStartJavaScript(w, script(b.context), setOf("*"))
        }
        w.webViewClient = PageClient(b, t)
        w.webChromeClient = PageChrome(b, t)
        w.setDownloadListener { url, _, disposition, mime, size -> b.given(t, url, disposition, mime, size) }
        w.setFindListener { at, of, done -> t.finding = t.finding?.copy(at = at, of = of, done = done) }
        w.onTouch = {
            t.touchedAt = b.now()
            t.dialogs = 0
        }
        w.setOnLongClickListener { held(b, t, w) }
        w.overScrollMode = View.OVER_SCROLL_NEVER
    }

    /** Light pages dark in the dark theme, where the phone's web view can: Android 13 says yes for one that is too old to. */
    @SuppressLint("RequiresFeature")
    fun darken(w: WebView, allowed: Boolean) {
        if (has(WebViewFeature.ALGORITHMIC_DARKENING)) runCatching { WebSettingsCompat.setAlgorithmicDarkeningAllowed(w.settings, allowed) }
    }

    /** The name the site is told, and with it the pages it gives: the phone's, or a computer's. */
    fun agent(b: Browser, t: Tab, w: WebView, own: String) {
        if (own.isEmpty()) return
        val name = if (b.sites.of(Address.site(t.url), t.isPrivate).desktop) Agents.desktop(own) else Agents.phone(own)
        if (w.settings.userAgentString != name) w.settings.userAgentString = name
    }

    /** A link or a picture held down; selecting words stays the page's own. */
    private fun held(b: Browser, t: Tab, w: WebView): Boolean {
        val hit = w.hitTestResult
        return when (hit.type) {
            WebView.HitTestResult.IMAGE_TYPE -> {
                val picture = hit.extra?.takeIf { Address.isWeb(it) } ?: return false
                b.ask(AskHeld(t, Held(picture = picture)))
                true
            }
            WebView.HitTestResult.SRC_ANCHOR_TYPE, WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                // The link's address and its words come a moment later.
                val message = Handler(Looper.getMainLooper()) { m ->
                    val link = m.data.getString("url")?.takeIf { it.length <= PageFinds.MAX_URL }
                    val picture = m.data.getString("src")?.takeIf { Address.isWeb(it) }
                    if (link != null || picture != null) {
                        b.ask(AskHeld(t, Held(link, m.data.getString("title")?.trim()?.take(300)?.ifEmpty { null }, picture)))
                    }
                    true
                }.obtainMessage()
                w.requestFocusNodeHref(message)
                true
            }
            else -> false
        }
    }
}

/**
 * What was seen of [t]'s page put in its state for the screen, a few times a second at most (a
 * page makes hundreds of requests). From any thread.
 */
internal fun Browser.refresh(t: Tab) {
    if (!t.telling.compareAndSet(false, true)) return
    main.launch {
        delay(180)
        t.telling.set(false)
        tell(t)
    }
}

/** The same at once, on the main thread. */
internal fun Browser.tell(t: Tab) {
    val r = t.records.now
    t.finds = r.finds.list()
    t.locked = r.finds.locked
    t.pieces = r.finds.pieces
    t.stopped = r.stopped
}

/** Where [t] can go back and forward to, from its web view. */
internal fun Browser.ways(t: Tab) {
    val w = t.web ?: return
    t.canGoBack = w.canGoBack()
    t.canGoForward = w.canGoForward()
}

/** Settings that reach the pages already open (the letters' size, dark pages). */
fun Browser.settle() {
    for (t in tabs) {
        val w = t.web ?: continue
        w.settings.textZoom = sizeFor(t)
        Pages.darken(w, settings.flow.value.darkPages)
    }
}

/** The page printed, or kept as a PDF: Android's own print sheet, over [window]. False when it can't. */
fun Browser.print(t: Tab, window: Context): Boolean {
    val w = t.web ?: return false
    val name = t.title.ifBlank { Address.shown(t.url) }.take(100)
    val printer = activity(window)?.getSystemService(Context.PRINT_SERVICE) as? android.print.PrintManager ?: return false
    return runCatching { printer.print(name, w.createPrintDocumentAdapter(name), null) }.isSuccess
}

/** The certificate of [t]'s page, read for a person; null for a page without one. */
fun Browser.certificate(t: Tab): CertLook? =
    (if (t.failure != null) t.failure?.certificate else t.web?.certificate)?.let { c -> runCatching { Certs.look(c) }.getOrNull() }
