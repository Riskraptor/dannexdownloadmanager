package ke.co.kavangi.dannex.browser

import android.graphics.Bitmap
import android.net.http.SslError
import android.os.Build
import android.view.ViewGroup
import android.webkit.HttpAuthHandler
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.annotation.RequiresApi
import androidx.webkit.WebViewFeature
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Follows one tab's pages: where they go, what they ask for, what goes wrong. */
internal class PageClient(private val b: Browser, private val t: Tab) : WebViewClient() {

    /**
     * Each request of the page, on the web view's own threads: an ad's is answered with nothing,
     * the rest are only looked at.
     */
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
        val url = request.url.toString()
        val headers = request.requestHeaders.orEmpty()
        if (request.isForMainFrame) {
            t.records.asked(url, headers)
            t.posted = url.takeIf { !request.method.equals("GET", ignoreCase = true) }
            return null
        }
        val page = t.records.page
        if (b.shieldUp(t, page) && b.shield.blocks(url, page, RequestKind.of(url, headers, false))) {
            t.records.stopped()
            b.figures.stopped()
            b.refresh(t)
            return nothing()
        }
        if (t.records.request(url, headers, null)) b.refresh(t)
        return null
    }

    @RequiresApi(Build.VERSION_CODES.N)
    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
        leads(view, request.url.toString(), request.hasGesture(), request.isForMainFrame)

    /** Before Android 7 nothing tells of a tap: a finger in the page a moment ago stands for it. */
    @Deprecated("Deprecated in Java")
    override fun shouldOverrideUrlLoading(view: WebView, url: String): Boolean = leads(view, url, b.now() - t.touchedAt < TAP_MS, true)

    private fun leads(view: WebView, url: String, touched: Boolean, main: Boolean): Boolean {
        when (val way = Leaving.decide(url, view.url ?: t.url, touched)) {
            Way.Here -> return false
            is Way.Instead -> if (main) view.loadUrl(way.url)
            is Way.Magnet -> b.magnet(t, way.link)
            is Way.OtherApp -> b.leave(t, way)
            is Way.Nowhere -> Unit
        }
        return true
    }

    override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
        // The web view's own page for an address that failed, not that page at last: trying again
        // takes the failure away first.
        if (t.failure?.let { Address.samePage(it.url, url) } == true) return
        t.records.started(url)
        t.fresh = false
        t.failure = null
        t.loading = true
        t.heldWindow = false
        t.heldFile = false
        t.pushes.another()
        cutOff(t)
        t.muted = false
        t.finding = null
        // Another site's icon goes; the same site's stays while its next page loads.
        val host = Address.host(url)
        if (host != t.host || t.icon == null) t.icon = host?.let { b.pictures.iconNow(it) }
        if (Address.isWeb(url)) t.url = url
        // Another site may have its own size of letters.
        view.settings.textZoom = b.sizeFor(t)
        b.tell(t)
        b.ways(t)
        b.started(t)
    }

    override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
        if (t.failure == null && Address.isWeb(url)) {
            if (t.records.moved(url)) b.tell(t)
            t.url = url
            if (!isReload) b.visited(t, url)
        }
        b.ways(t)
        b.write()
    }

    override fun onPageFinished(view: WebView, url: String) {
        t.loading = false
        t.progress = 100
        // An older web view takes no script at a page's start: it is run now, in the page itself.
        if (has(WebViewFeature.WEB_MESSAGE_LISTENER) && !has(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            view.evaluateJavascript(Pages.script(b.context), null)
        }
        b.ways(t)
        b.write()
        b.scope.launch(Dispatchers.IO) { b.writeFigures() }
    }

    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
        if (!request.isForMainFrame) return
        val why = when (error.errorCode) {
            ERROR_HOST_LOOKUP -> Trouble.NO_SITE
            ERROR_CONNECT, ERROR_TIMEOUT, ERROR_IO, ERROR_FAILED_SSL_HANDSHAKE -> Trouble.NO_ANSWER
            else -> Trouble.OTHER
        }
        fail(Failure(request.url.toString(), if (b.offline()) Trouble.OFFLINE else why, error.description?.toString()?.take(200)))
    }

    /** A certificate that isn't good ends there: nothing is sent to that site, and there is no way past. */
    override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
        handler.cancel()
        val url = error.url ?: return
        // A picture's or a script's, on a page that is fine itself: only that is missing.
        if (!t.records.isPage(url)) return
        fail(Failure(url, Trouble.NOT_SAFE, certificate = error.certificate, problem = Certs.problem(error)))
    }

    private fun fail(f: Failure) {
        t.failure = f
        if (Address.isWeb(f.url)) t.url = f.url
        t.loading = false
        t.progress = 100
        t.title = ""
        t.icon = null
        b.started(t)
    }

    override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String?) {
        if (b.current !== t) return handler.cancel()
        b.ask(AskSignIn(t, host, Address.isSecure(t.records.page), { name, password -> handler.proceed(name, password) }, { handler.cancel() }))
    }

    /**
     * The page's process is gone (the phone needed its memory, or it crashed): the tab stays, and
     * its page is loaded again when it is looked at.
     */
    @RequiresApi(Build.VERSION_CODES.O)
    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        (view.parent as? ViewGroup)?.removeView(view)
        if (t.web === view) {
            t.web = null
            t.speaker = null
            t.loading = false
            cutOff(t)
            if (b.current === t && !t.isStart) t.failure = Failure(t.url, Trouble.STOPPED)
        }
        view.destroy()
        return true
    }

    companion object {
        private const val TAP_MS = 1_500L

        /** The answer to an ad's request: there, and empty. */
        fun nothing() = WebResourceResponse("text/plain", "utf-8", ByteArray(0).inputStream())
    }
}
