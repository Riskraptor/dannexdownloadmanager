package ke.co.kavangi.dannex.browser

/** A bookmark, or a folder of them (no [url]), as a bookmarks file holds it. */
data class Kept(val title: String, val url: String? = null, val addedAt: Long = 0, val inside: List<Kept> = emptyList()) {
    val isFolder: Boolean get() = url == null

    fun count(): Int = if (isFolder) inside.sumOf { it.count() } else 1
}

/**
 * Bookmarks as the HTML file every browser writes and reads ("Netscape bookmark file"): what is
 * exported here opens in any of them, and theirs here.
 */
object BookmarkHtml {
    const val MAX_FILE = 20 * 1024 * 1024
    private const val MAX_ITEMS = 20_000
    private const val MAX_DEPTH = 24

    private val TAG = Regex("<(/?)(DL|H3|A)\\b([^>]*)>", RegexOption.IGNORE_CASE)
    private val HREF = Regex("HREF\\s*=\\s*\"([^\"]*)\"", RegexOption.IGNORE_CASE)
    private val DATE = Regex("ADD_DATE\\s*=\\s*\"(\\d{1,13})\"", RegexOption.IGNORE_CASE)
    private val ANY_TAG = Regex("<[^>]*>")
    private val SPACES = Regex("\\s+")
    private val ENTITY = Regex("&(#x[0-9a-fA-F]{1,6}|#\\d{1,7}|[a-z]{2,6});")

    fun write(items: List<Kept>, title: String): String = buildString {
        append("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n")
        append("<TITLE>").append(escape(title)).append("</TITLE>\n<H1>").append(escape(title)).append("</H1>\n")
        list(items, 0)
    }

    private fun StringBuilder.list(items: List<Kept>, depth: Int) {
        val pad = "    ".repeat(depth)
        append(pad).append("<DL><p>\n")
        for (k in items) {
            val at = if (k.addedAt > 0) " ADD_DATE=\"${k.addedAt / 1000}\"" else ""
            append(pad).append("    ")
            if (k.url == null) {
                append("<DT><H3").append(at).append('>').append(escape(k.title)).append("</H3>\n")
                list(k.inside, depth + 1)
            } else {
                append("<DT><A HREF=\"").append(escape(k.url)).append('"').append(at).append('>').append(escape(k.title)).append("</A>\n")
            }
        }
        append(pad).append("</DL><p>\n")
    }

    private class Open(val title: String, val at: Long, val items: MutableList<Kept> = mutableListOf())

    /**
     * The bookmarks in [html], folders kept; only pages of the web (a bookmark that runs a script
     * isn't one). Empty when it is no such file.
     */
    fun read(html: String): List<Kept> {
        val stack = ArrayDeque(listOf(Open("", 0)))
        var folder: Pair<String, Long>? = null
        var count = 0
        var at = 0
        while (count < MAX_ITEMS) {
            val m = TAG.find(html, at) ?: break
            at = m.range.last + 1
            val closing = m.groupValues[1].isNotEmpty()
            val attributes = m.groupValues[3]
            when (m.groupValues[2].uppercase()) {
                "H3" -> if (!closing) {
                    val end = html.indexOf("</h3>", at, ignoreCase = true)
                    if (end < 0) break
                    folder = text(html.substring(at, end)) to date(attributes)
                    at = end
                }
                "DL" -> if (closing) {
                    if (stack.size > 1) close(stack)
                } else {
                    val f = folder
                    folder = null
                    // The file's own list (no folder named before it) holds its items here.
                    if (stack.size <= MAX_DEPTH) stack.addLast(Open(f?.first.orEmpty(), f?.second ?: 0))
                }
                "A" -> if (!closing) {
                    val end = html.indexOf("</a>", at, ignoreCase = true)
                    if (end < 0) break
                    val url = HREF.find(attributes)?.groupValues?.get(1)?.let(::unescape)?.trim()
                    if (url != null && Address.isWeb(url) && url.length <= TabStore.MAX_URL) {
                        stack.last().items += Kept(text(html.substring(at, end)).ifBlank { Address.host(url).orEmpty() }, url, date(attributes))
                        count++
                    }
                    at = end
                }
            }
        }
        while (stack.size > 1) close(stack)
        return stack.last().items
    }

    /** The innermost list ended: a folder of the one around it, or (nameless) simply part of it. */
    private fun close(stack: ArrayDeque<Open>) {
        val done = stack.removeLast()
        if (done.title.isBlank()) stack.last().items += done.items else stack.last().items += Kept(done.title, null, done.at, done.items)
    }

    /** When it was added: seconds in the file (some write milliseconds). */
    private fun date(attributes: String): Long =
        DATE.find(attributes)?.groupValues?.get(1)?.toLongOrNull()?.let { if (it > 99_999_999_999) it else it * 1000 } ?: 0

    private fun text(html: String): String = unescape(html.replace(ANY_TAG, "")).replace(SPACES, " ").trim().take(500)

    private fun escape(s: String): String = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

    private fun unescape(s: String): String = ENTITY.replace(s) { m ->
        when (val e = m.groupValues[1]) {
            "amp" -> "&"
            "lt" -> "<"
            "gt" -> ">"
            "quot" -> "\""
            "apos" -> "'"
            "nbsp" -> " "
            else -> {
                val code = when {
                    e.startsWith("#x") -> e.substring(2).toIntOrNull(16)
                    e.startsWith("#") -> e.substring(1).toIntOrNull()
                    else -> null
                }
                if (code != null && Character.isValidCodePoint(code) && code !in 0xD800..0xDFFF) String(Character.toChars(code)) else m.value
            }
        }
    }
}
