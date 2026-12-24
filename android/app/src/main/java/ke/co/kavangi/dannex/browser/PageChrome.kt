package ke.co.kavangi.dannex.browser

import android.graphics.Bitmap
import android.net.Uri
import android.os.Message
import android.view.View
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView

/** What a tab's page shows and asks round itself: its title, new windows, questions, a whole-screen video. */
internal class PageChrome(private val b: Browser, private val t: Tab) : WebChromeClient() {

    override fun onProgressChanged(view: WebView, progress: Int) {
        t.progress = progress
        if (progress >= 100) t.loading = false
    }

    override fun onReceivedTitle(view: WebView, title: String?) {
        if (t.failure != null) return
        // A page without a title is given its address for one: the bar says that better.
        val text = title?.trim()?.take(300).orEmpty()
        val address = view.url.orEmpty()
        t.title = if (text == address || "https://$text" == address || "http://$text" == address) "" else text
        b.titled(t)
    }

    override fun onReceivedIcon(view: WebView, icon: Bitmap?) {
        if (icon == null || t.failure != null) return
        t.icon = icon
        t.host?.let { b.pictures.icon(it, icon, t.isPrivate) }
    }

    /** A window the person tapped for opens in a tab; one the page opens by itself is held back, with a word of it. */
    override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
        if (!isUserGesture && !b.sites.of(Address.site(t.url), t.isPrivate).popups) {
            t.heldWindow = true
            return false
        }
        val into = resultMsg.obj as? WebView.WebViewTransport ?: return false
        into.webView = (b.window(t) ?: return false).web
        resultMsg.sendToTarget()
        return true
    }

    override fun onCloseWindow(window: WebView) {
        // Only a window that a page opened may be closed by one.
        if (t.parent != null) b.close(t, quiet = true)
    }

    // ---- what a site may use --------------------------------------------------------------------

    override fun onPermissionRequest(request: PermissionRequest) {
        val uses = request.resources.mapNotNull { BY_RESOURCE[it] }.toSet()
        val origin = Address.origin(request.origin.toString())
        // Anything else (music instruments) isn't given, nor anything to a page nobody looks at.
        if (origin == null || uses.isEmpty() || uses.size < request.resources.size || b.current !== t) return request.deny()
        b.use(t, origin, uses, request) { yes -> if (yes) request.grant(request.resources) else request.deny() }
    }

    override fun onPermissionRequestCanceled(request: PermissionRequest) = b.unasked(request)

    override fun onGeolocationPermissionsShowPrompt(origin: String, callback: GeolocationPermissions.Callback) {
        val from = Address.origin(origin)
        if (from == null || b.current !== t) return callback.invoke(origin, false, false)
        // The web view isn't left to remember it: the site's own sheet shows it and changes it.
        b.use(t, from, setOf(Use.LOCATION), callback) { yes -> callback.invoke(origin, yes, false) }
    }

    override fun onGeolocationPermissionsHidePrompt() {
        b.asks.filter { it is AskUse && it.tab === t && it.uses == setOf(Use.LOCATION) }.forEach(b::dismiss)
    }

    override fun onShowFileChooser(view: WebView, answer: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
        b.ask(AskFiles(t, params, answer))
        return true
    }

    // ---- a page's own questions --------------------------------------------------------------------

    override fun onJsAlert(view: WebView, url: String, message: String?, result: JsResult): Boolean = says(url, message, AskPage.Kind.SAYS, "", result)

    override fun onJsConfirm(view: WebView, url: String, message: String?, result: JsResult): Boolean = says(url, message, AskPage.Kind.CONFIRM, "", result)

    override fun onJsPrompt(view: WebView, url: String, message: String?, given: String?, result: JsPromptResult): Boolean =
        says(url, message, AskPage.Kind.PROMPT, given.orEmpty(), result)

    override fun onJsBeforeUnload(view: WebView, url: String, message: String?, result: JsResult): Boolean = says(url, null, AskPage.Kind.LEAVE, "", result)

    private fun says(url: String, text: String?, kind: AskPage.Kind, given: String, result: JsResult): Boolean {
        // A page nobody looks at, or one that was told to stop, gets no for an answer: every page
        // waits while one of them asks.
        if (b.current !== t || t.muted) {
            if (kind == AskPage.Kind.LEAVE) result.confirm() else result.cancel()
            return true
        }
        t.dialogs++
        b.ask(
            AskPage(t, Address.host(url), text.orEmpty().take(MAX_TEXT), kind, given.take(MAX_TEXT), again = t.dialogs > 2) { answer ->
                when {
                    answer == null -> result.cancel()
                    result is JsPromptResult -> result.confirm(answer)
                    else -> result.confirm()
                }
            },
        )
        return true
    }

    // ---- a video over the whole screen ---------------------------------------------------------------

    override fun onShowCustomView(view: View, callback: CustomViewCallback) {
        if (b.whole != null || b.current !== t) return callback.onCustomViewHidden()
        b.whole = Browser.Whole(t, view, callback)
    }

    override fun onHideCustomView() {
        if (b.whole?.tab === t) b.leaveWhole()
    }

    /** No grey play sign in the place of a picture that a video doesn't have. */
    override fun getDefaultVideoPoster(): Bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)

    /** Pages' own notes hold their addresses: not for the phone's log. */
    override fun onConsoleMessage(message: ConsoleMessage): Boolean = true

    private companion object {
        const val MAX_TEXT = 2_000
        val BY_RESOURCE = mapOf(
            PermissionRequest.RESOURCE_VIDEO_CAPTURE to Use.CAMERA,
            PermissionRequest.RESOURCE_AUDIO_CAPTURE to Use.MICROPHONE,
            PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID to Use.PROTECTED_VIDEO,
        )
    }
}
