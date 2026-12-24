package ke.co.kavangi.dannex.browser

import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.net.IDN
import java.net.URLDecoder
import java.net.URLEncoder

/** A search engine the address field can use, its name as it calls itself (never translated). */
enum class SearchEngine(val id: String, val title: String, private val before: String) {
    DUCKDUCKGO("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    GOOGLE("google", "Google", "https://www.google.com/search?q="),
    BING("bing", "Bing", "https://www.bing.com/search?q="),
    BRAVE("brave", "Brave Search", "https://search.brave.com/search?q="),
    STARTPAGE("startpage", "Startpage", "https://www.startpage.com/do/search?q=");

    fun search(words: String): String = before + URLEncoder.encode(words, "UTF-8")

    /** The words this engine was asked for when [url] is one of its result pages, or null. */
    fun wordsIn(url: String): String? {
        if (!page(url).equals(page(before), ignoreCase = true)) return null
        val q = url.substringBefore('#').substringAfter('?', "").split('&').firstOrNull { it.startsWith("q=") } ?: return null
        return runCatching { URLDecoder.decode(q.substring(2), "UTF-8") }.getOrNull()?.trim()?.takeIf { it.isNotEmpty() }
    }

    /** [url]'s page alone, with or without `www.` the same. */
    private fun page(url: String) = url.substringBefore('#').substringBefore('?').replace("://www.", "://").trimEnd('/')

    companion object {
        fun of(id: String?): SearchEngine = entries.firstOrNull { it.id == id } ?: DUCKDUCKGO

        /** The words searched for when [url] is a result page of any engine here. */
        fun wordsOf(url: String): String? = entries.firstNotNullOfOrNull { it.wordsIn(url) }
    }
}

/** What was typed in the address field: a page's address, or words to search for. */
sealed interface Meant {
    val url: String

    /** A page; [guessed]: the person typed no `https://`, so a site without it may be tried next. */
    data class Page(override val url: String, val guessed: Boolean = false) : Meant
    data class Search(override val url: String, val words: String) : Meant
}

/** Addresses: what the person typed, and how one is shown. Nothing of Android in here. */
object Address {
    private const val MAX = 8_192

    /** Words after a dot that are a file's type far more often than a site's ending. */
    private val NOT_ENDINGS = setOf(
        "apk", "avi", "bat", "bmp", "cfg", "css", "csv", "doc", "docx", "exe", "flac", "gif", "gz", "htm", "html", "ini", "iso", "jar",
        "java", "jpeg", "jpg", "js", "json", "jsx", "kt", "log", "m4a", "mkv", "mp3", "mp4", "msi", "ogg", "pdf", "php", "png", "ppt", "pptx",
        "rar", "rtf", "srt", "svg", "tar", "torrent", "ts", "tsx", "txt", "wav", "webm", "webp", "xls", "xlsx", "xml", "yaml", "yml",
    )

    /** What [typed] means: an address, else a search with [engine]; null when there is nothing in it. */
    fun meant(typed: String, engine: SearchEngine): Meant? {
        val text = typed.trim().take(MAX)
        if (text.isEmpty()) return null
        return page(text) ?: Meant.Search(engine.search(text), text)
    }

    private fun page(text: String): Meant.Page? {
        if (text.any { it.isWhitespace() }) return null
        val scheme = Regex("^(https?)://", RegexOption.IGNORE_CASE).find(text)
        if (scheme != null) {
            val rest = text.substring(scheme.value.length)
            val host = hostPart(rest) ?: return null
            return asciiHost(host)?.let { Meant.Page(scheme.value.lowercase() + it + rest.substring(host.length)) }
        }
        val host = hostPart(text) ?: return null
        // A mail address is looked for, not opened; nor is a scheme this browser doesn't open.
        if ('@' in text.substringBefore('/') || text.substringBefore('/').let { it.count { c -> c == ':' } == 1 && it.substringAfter(':').toIntOrNull() == null }) return null
        val port = text.substring(host.length).let { it.startsWith(':') }
        val path = '/' in text
        val ascii = asciiHost(host) ?: return null
        val rest = text.substring(host.length)
        if (isIp(ascii) || ascii == "localhost" || ascii.endsWith(".localhost")) return Meant.Page("http://$ascii$rest")
        val labels = ascii.split('.')
        if (labels.size == 1) {
            // "router:8080" and "intranet/" are addresses on this network; one word alone is a
            // search, and so are "1:30" and "3/4".
            return if ((port || path) && !ascii.all(Char::isDigit)) Meant.Page("http://$ascii$rest") else null
        }
        val ending = labels.last()
        val real = ending.startsWith("xn--") || (ending.length >= 2 && ending.all { it in 'a'..'z' })
        if (!real) return null
        if (ending in NOT_ENDINGS && !port && !path && labels.first() != "www") return null
        return Meant.Page("https://$ascii$rest", guessed = true)
    }

    /** [text] up to its port, path or query: what must be a host. */
    private fun hostPart(text: String): String? {
        if (text.startsWith('[')) {
            val end = text.indexOf(']')
            return if (end > 2) text.substring(0, end + 1) else null
        }
        val end = text.indexOfFirst { it == '/' || it == ':' || it == '?' || it == '#' }
        return (if (end < 0) text else text.substring(0, end)).takeIf { it.isNotEmpty() && it.length <= 253 }
    }

    private fun asciiHost(host: String): String? {
        if (host.startsWith('[')) return host.takeIf { h -> h.drop(1).dropLast(1).all { it.isDigit() || it in 'a'..'f' || it in 'A'..'F' || it == ':' || it == '.' } }
        val ascii = runCatching { IDN.toASCII(host.trimEnd('.'), IDN.ALLOW_UNASSIGNED) }.getOrNull()?.lowercase() ?: return null
        val good = ascii.split('.').all { l -> l.isNotEmpty() && l.length <= 63 && !l.startsWith('-') && !l.endsWith('-') && l.all { it in 'a'..'z' || it in '0'..'9' || it == '-' || it == '_' } }
        return ascii.takeIf { good }
    }

    private fun isIp(host: String): Boolean = host.startsWith('[') ||
        host.split('.').let { p -> p.size == 4 && p.all { (it.toIntOrNull() ?: -1) in 0..255 && it.length <= 3 } }

    fun isWeb(url: String?): Boolean = url != null && (url.startsWith("https://", true) || url.startsWith("http://", true)) && host(url) != null

    fun isSecure(url: String): Boolean = url.startsWith("https://", ignoreCase = true)

    /** The address of [url]'s site as the web counts it: scheme, host and port (`https://a.example:8443`). */
    fun origin(url: String): String? {
        if (!isWeb(url)) return null
        val scheme = url.substringBefore("://").lowercase()
        val rest = url.substringAfter("://").substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@').lowercase()
        val port = if (scheme == "https") ":443" else ":80"
        return "$scheme://${rest.removeSuffix(port)}"
    }

    /** [url]'s host, lowercase, without its `www.`; null when it has none. */
    fun host(url: String?): String? {
        if (url == null) return null
        val after = url.substringAfter("://", "").takeIf { it.isNotEmpty() } ?: return null
        val authority = after.substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@')
        val host = if (authority.startsWith('[')) authority.substringBefore(']') + "]" else authority.substringBefore(':')
        return host.lowercase().trimEnd('.').removePrefix("www.").takeIf { it.isNotEmpty() && it != "]" }
    }

    /** The host asked about last and its site: a page's many requests ask for the same one. */
    @Volatile
    private var last: Pair<String, String>? = null

    /**
     * The site a host belongs to, as browsers count it (the public suffix list, OkHttp's copy):
     * `m.news.example.co.ke` is `example.co.ke`'s, and `one.github.io` and `two.github.io` are two
     * people's. Where the list names no site (an IP address, a bare name, a list that can't be
     * read) a host is a site of its own.
     */
    fun site(url: String?): String? {
        val u = url?.toHttpUrlOrNull() ?: return host(url)
        last?.let { if (it.first == u.host) return it.second }
        val alone = u.host.trimEnd('.')
        return runCatching { u.topPrivateDomain() ?: alone }.onSuccess { last = u.host to it }.getOrDefault(alone)
    }

    /** Whether [a] and [b] are the same page, whatever part of it they point at. */
    fun samePage(a: String?, b: String?): Boolean = a != null && b != null && a.substringBefore('#').trimEnd('/') == b.substringBefore('#').trimEnd('/')

    /** How the bar says where it is: the words of a search, else the host. */
    fun shown(url: String): String = SearchEngine.wordsOf(url) ?: host(url) ?: url

    /** What stands in the field when it is opened for editing: the whole address, readable. */
    fun editable(url: String): String = SearchEngine.wordsOf(url) ?: url
}
