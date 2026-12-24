package ke.co.kavangi.dannex.browser

import android.net.Uri
import android.webkit.WebView
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import ke.co.kavangi.dannex.video.PageMedia
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * What Dannex's script in [t]'s pages says, and what it is told back. The page itself could say
 * the same things: every word is read within limits ([PageMessage]), and an address counts only
 * where the web view itself vouches for it (the message's origin).
 */
internal class PageBridge(private val b: Browser, private val t: Tab) : WebViewCompat.WebMessageListener {
    /** One message after another: the pieces of a file come in their order. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val line = Dispatchers.IO.limitedParallelism(1)

    override fun onPostMessage(view: WebView, message: WebMessageCompat, sourceOrigin: Uri, isMainFrame: Boolean, replyProxy: JavaScriptReplyProxy) {
        val text = runCatching { message.data }.getOrNull() ?: return
        // Not after what waits in line: the file it names is on its way already.
        if (PageMessage.names(text)) {
            (PageMessage.read(text) as? PageMessage.Name)?.let { b.named(t, it.url, it.name) }
            return
        }
        val origin = sourceOrigin.toString()
        val record = t.records.now
        val page = t.records.page
        b.scope.launch(line) {
            when (val m = PageMessage.read(text) ?: return@launch) {
                is PageMessage.Start -> {
                    // The way back to the page itself, for the files it makes.
                    if (isMainFrame) t.speaker = { runCatching { replyProxy.postMessage(it) } }
                    val url = vouched(m.url, origin)
                    if (url != null && b.shieldUp(t, page) && b.settings.flow.value.shieldHides) reply(replyProxy, b.shield.hides(url).orEmpty(), more = true)
                    if (isMainFrame && b.sites.of(Address.site(page), t.isPrivate).desktop) {
                        withContext(Dispatchers.Main) { runCatching { replyProxy.postMessage(WIDE) } }
                    }
                }
                is PageMessage.Names -> {
                    val url = vouched(m.url, origin) ?: return@launch
                    if (!b.shieldUp(t, page)) return@launch
                    b.shield.hides(url, m.classes, m.ids)?.takeIf { it.isNotEmpty() }?.let { reply(replyProxy, it, more = false) }
                }
                is PageMessage.Found -> {
                    val up = b.shieldUp(t, page)
                    var news = false
                    for (s in m.seen) {
                        // An advert's own film isn't the page's.
                        if (up && s.kind != PageMedia.Kind.FILE && b.shield.blocks(s.url, page, "media")) continue
                        if (record.finds.element(s)) news = true
                    }
                    if (news) b.refresh(t)
                }
                PageMessage.Locked -> if (record.finds.lock()) b.refresh(t)
                PageMessage.Pieces -> if (record.finds.piecesSeen()) b.refresh(t)
                is PageMessage.Name -> withContext(Dispatchers.Main) { b.named(t, m.url, m.name) }
                // Only the page itself sends a file, and only one it was asked for (its key).
                is PageMessage.Size -> if (isMainFrame) b.begins(m)
                is PageMessage.Piece -> if (isMainFrame) piece(m)
                is PageMessage.Broken -> if (isMainFrame) broken(m.key)
            }
        }
    }

    private suspend fun reply(to: JavaScriptReplyProxy, selectors: String, more: Boolean) {
        val text = buildJsonObject {
            put("t", "hide")
            put("s", selectors)
            put("more", more)
        }.toString()
        // The frame may have gone meanwhile.
        withContext(Dispatchers.Main) { runCatching { to.postMessage(text) } }
    }

    /** [url] if it is of the [origin] the message came from, else that origin itself; null for a page without one. */
    private fun vouched(url: String, origin: String): String? = when {
        !Address.isWeb("$origin/") -> null
        url.length <= PageFinds.MAX_URL && Address.origin(url) == Address.origin("$origin/") -> url
        else -> "$origin/"
    }

    private companion object {
        /** The page is laid out as on a computer's screen. */
        const val WIDE = """{"t":"wide"}"""
    }
}
