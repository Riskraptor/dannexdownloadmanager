package ke.co.kavangi.dannex.share

import ke.co.kavangi.dannex.naming.Links
import java.net.URI
import java.net.URLDecoder

/**
 * A download Dannex's extension caught in Firefox on this phone, handed over as
 * `dannex://add?url=<address>&title=<name>` (extension/background/phone.js). Any web page may open
 * such a link too, so it is only ever a question: the sheet shows it and waits for a tap (never
 * the remembered one-tap choice), it never pairs, and only a web or magnet address is taken.
 */
object BrowserLink {
    const val SCHEME = "dannex"
    const val HOST = "add"

    /** The longest name taken from the link (the sheet shows it, the file may be named by it). */
    private const val MAX_TITLE = 300

    /** The download in [raw], or null when it isn't one of these links or holds no address taken. */
    fun parse(raw: String?): Payload? {
        raw ?: return null
        val uri = runCatching { URI(raw.trim()) }.getOrNull() ?: return null
        if (!uri.scheme.equals(SCHEME, true) || !uri.host.equals(HOST, true)) return null
        val params = (uri.rawQuery ?: return null).split('&').mapNotNull { part ->
            val eq = part.indexOf('=')
            if (eq <= 0) return@mapNotNull null
            val value = runCatching { URLDecoder.decode(part.substring(eq + 1), "UTF-8") }.getOrNull() ?: return@mapNotNull null
            part.substring(0, eq) to value
        }.toMap()
        val url = params["url"]?.trim()?.takeIf { Links.isHttp(it) || (Links.isMagnet(it) && Links.downloadable(it)) } ?: return null
        val title = params["title"]?.replace(Regex("\\s+"), " ")?.trim()?.take(MAX_TITLE)?.takeIf { it.isNotEmpty() }
        return Payload(title = title, url = url, fromBrowser = true)
    }
}
