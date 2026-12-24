package ke.co.kavangi.dannex.core

import ke.co.kavangi.dannex.browser.Address
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.Response

/**
 * What a page's request carried stays with that page's site. Cookies and the page's own lines are
 * written into a request by hand, and a client that follows a redirect carries them on to
 * whatever host it leads to; a browser never does. As a network interceptor it sees each hop: one
 * that left the site is asked with only what any request says, and each other address is told of
 * the page no more than a browser tells it ([Referers]).
 */
object SiteCookies : Interceptor {
    /** The lines that say nothing of the person or the page: what is wanted, and by what browser. */
    private val EVERYWHERE = setOf(
        "host", "connection", "user-agent", "accept", "accept-encoding", "accept-language", "range", "if-range", "if-none-match", "if-modified-since",
        "cache-control", "content-type", "content-length", "transfer-encoding", "referer",
    )

    override fun intercept(chain: Interceptor.Chain): Response {
        val asked = chain.call().request().url.toString()
        val now = chain.request()
        val to = now.url.toString()
        if (to == asked) return chain.proceed(now)
        val next = now.newBuilder()
        if (!goWith(asked, to)) now.headers.names().filterNot { it.lowercase() in EVERYWHERE }.forEach(next::removeHeader)
        val told = Referers.onward(now.header("Referer"), asked, to)
        if (told == null) next.removeHeader("Referer") else next.header("Referer", told)
        return chain.proceed(next.build())
    }

    /**
     * Whether the cookies of [from] may go to [to]: the same site (its other hosts too, as files
     * are often on one), and never from a secure address to one that isn't.
     */
    fun goWith(from: String, to: String): Boolean =
        Address.site(from) != null && Address.site(from) == Address.site(to) && (Address.isSecure(to) || !Address.isSecure(from))
}

/** What a site is told of the page that leads to it: as much as a browser says by itself. */
object Referers {
    /** A longer address is told as its site alone (as browsers do). */
    private const val MAX = 4_096

    /**
     * [page] as [to] is told of it: the whole address within the very same site and port, only
     * the site's own to any other, nothing from a secure page to an address that isn't. Never a
     * name and password, nor the part of the page.
     */
    fun of(page: String?, to: String): String? {
        val from = page?.toHttpUrlOrNull() ?: return null
        val there = to.toHttpUrlOrNull() ?: return null
        if (from.isHttps && !there.isHttps) return null
        val whole = if (same(from, there)) from.newBuilder().username("").password("").fragment(null).build().toString() else null
        return whole?.takeIf { it.length <= MAX } ?: HttpUrl.Builder().scheme(from.scheme).host(from.host).port(from.port).build().toString()
    }

    /** The [told] line of a request for [asked] when it goes on to [to]: as it is at the same place, else cut down for the other. */
    fun onward(told: String?, asked: String, to: String): String? {
        val a = asked.toHttpUrlOrNull()
        val b = to.toHttpUrlOrNull()
        return if (a != null && b != null && same(a, b)) told else of(told, to)
    }

    private fun same(a: HttpUrl, b: HttpUrl) = a.scheme == b.scheme && a.host == b.host && a.port == b.port
}
