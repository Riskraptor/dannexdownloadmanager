package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.browser.Address as BrowserAddress

/** What the page reader is asked, word for word: apart from Android, so it can be checked against the reader itself. */
object Asks {
    /** A look takes at most this long: a site that hasn't answered by then won't. */
    const val LOOK_MS = 90_000L

    /** The most an answer may be: a video's is under 2 MB, a post's with many videos a few. */
    const val MAX_ANSWER = 12 * 1024 * 1024

    /** Entries of a list read at once; more when the person goes on down. */
    const val PAGE = 100

    /** As the desktop: a list goes on up to here. */
    const val MAX_ENTRIES = 20_000

    /**
     * Look at [url]: one video's streams, a post's videos, or entries [from] to [to] of a list.
     * [js]: the engine some sites' own page code is run with. [cookies]: a file, gone afterwards.
     * [cache]: what the reader may remember between looks; null (a private tab): nothing.
     */
    fun look(url: String, js: String, cookies: String? = null, userAgent: String? = null, referer: String? = null, cache: String? = null, from: Int = 1, to: Int = PAGE): List<String> {
        require(Address.valid(url)) { "not a web address" }
        return buildList {
            // Nothing but what is said here: no settings of its own, no add-ons, no programs after it.
            addAll(listOf("--ignore-config", "--no-plugin-dirs", "--no-exec", "--no-update", "--encoding", "utf-8", "--no-colors", "--no-warnings"))
            addAll(listOf("--no-js-runtimes", "--js-runtimes", "quickjs:$js"))
            addAll(listOf("--socket-timeout", "20", "--retries", "3", "--extractor-retries", "2"))
            // Any stream will do: the choice is made here, not there.
            addAll(listOf("-J", "-f", "b*", "--no-playlist", "--flat-playlist", "--playlist-items", "$from:$to"))
            if (cache == null) add("--no-cache-dir") else addAll(listOf("--cache-dir", cache))
            cookies?.let { addAll(listOf("--cookies", it)) }
            line(userAgent)?.let { addAll(listOf("--user-agent", it)) }
            line(referer)?.takeIf { Address.valid(it) }?.let { addAll(listOf("--referer", it)) }
            add("--")
            add(url)
        }
    }

    /** Only whether it starts, and which it is. */
    val version = listOf("--ignore-config", "--no-plugin-dirs", "--no-update", "--version")

    /** A header's value: one line, or none. */
    private fun line(s: String?): String? = s?.trim()?.takeIf { it.isNotEmpty() && it.length < 4_096 && it.none { c -> c < ' ' || c == '\u007f' } }

    /**
     * The browser's cookies for [url]'s site (`a=1; b=2`) as the file the reader takes them
     * from, for that site and what is under its name only; a secure page's over secure connections only.
     */
    fun cookieFile(url: String, cookies: String): String? {
        val site = BrowserAddress.site(url) ?: return null
        val secure = if (Address.secure(url)) "TRUE" else "FALSE"
        val lines = cookies.split(';').mapNotNull { c ->
            val name = c.substringBefore('=').trim()
            val value = c.substringAfter('=', "").trim()
            if (name.isEmpty() || '=' !in c || (name + value).any { it < ' ' || it == '\u007f' }) null else ".$site\tTRUE\t/\t$secure\t0\t$name\t$value"
        }
        if (lines.isEmpty()) return null
        return lines.joinToString("\n", "# Netscape HTTP Cookie File\n", "\n")
    }
}
