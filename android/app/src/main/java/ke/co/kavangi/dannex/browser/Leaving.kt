package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.naming.Naming

/** What becomes of an address a page goes to: most stay in the tab; some leave the browser, asked first. */
sealed interface Way {
    /** The tab opens it, as any page. */
    data object Here : Way

    /** The tab opens [url] in its place (an app's link that names a page for phones without the app). */
    data class Instead(val url: String) : Way

    /** Another app would take it: the person is asked. [page]: what the tab shows when they say no. */
    data class OtherApp(val link: String, val scheme: String, val app: String?, val page: String?) : Way

    /** A magnet link: Dannex's own. */
    data class Magnet(val link: String) : Way

    /** Nothing happens: [why]. */
    data class Nowhere(val why: Why) : Way

    enum class Why {
        /** No page may open it (a file on the phone, a script). */
        FORBIDDEN,

        /** The page tried by itself, with nobody touching it. */
        UNTOUCHED,
    }
}

/** The rules for links that leave a page. Nothing of Android in here. */
object Leaving {
    /** Never from a page: the phone's own files and data, and scripts as addresses. */
    private val FORBIDDEN = setOf(
        "file", "content", "javascript", "data", "about", "chrome", "chrome-extension", "android-app", "jar", "filesystem", "view-source", "android.resource",
    )

    /**
     * Where [url], which the page [from] goes to, is taken. [touched]: a person's tap led there.
     * [own]: links Dannex itself would open (they don't leave).
     */
    fun decide(url: String, from: String?, touched: Boolean, own: (String) -> Boolean = { false }): Way {
        val scheme = url.substringBefore(':', "").lowercase()
        return when {
            scheme == "http" || scheme == "https" || scheme == "blob" -> Way.Here
            url == "about:blank" || url.startsWith("about:srcdoc") -> Way.Here
            scheme in FORBIDDEN || scheme.isEmpty() || !scheme.all { it.isLetterOrDigit() || it in "+.-" } -> Way.Nowhere(Way.Why.FORBIDDEN)
            scheme == "intent" -> intent(url, from, touched, own)
            !touched -> Way.Nowhere(Way.Why.UNTOUCHED)
            scheme == "magnet" -> Way.Magnet(url)
            else -> Way.OtherApp(url, scheme, null, null)
        }
    }

    /** An `intent:` link: the app it names, and the page it gives for phones without that app. */
    private fun intent(url: String, from: String?, touched: Boolean, own: (String) -> Boolean): Way {
        val marks = url.substringAfter("#Intent;", "").split(';')
        fun mark(name: String) =
            marks.firstOrNull { it.startsWith("$name=") }?.substringAfter('=')?.let { Naming.percentDecode(it) }?.takeIf { it.isNotBlank() }

        val scheme = mark("scheme")?.lowercase()
        val app = mark("package")?.takeIf { p -> p.all { it.isLetterOrDigit() || it == '.' || it == '_' } }
        val page = mark("S.browser_fallback_url")?.takeIf { Address.isWeb(it) && !Address.samePage(it, from) }
        val body = url.substringAfter("intent:").substringBefore("#Intent;")
        val link = if (scheme != null && body.startsWith("//")) "$scheme:$body" else null
        return when {
            scheme in FORBIDDEN -> page?.let { Way.Instead(it) } ?: Way.Nowhere(Way.Why.FORBIDDEN)
            // A page of the web written as an app's link, for no app or for Dannex: this tab shows it.
            link != null && Address.isWeb(link) && (app == null || own(link)) -> Way.Instead(link)
            // Not touched: the page it names, if any; never an app by itself.
            !touched -> page?.let { Way.Instead(it) } ?: Way.Nowhere(Way.Why.UNTOUCHED)
            else -> Way.OtherApp(url, scheme ?: "intent", app, page ?: link?.takeIf { Address.isWeb(it) && !Address.samePage(it, from) })
        }
    }
}
