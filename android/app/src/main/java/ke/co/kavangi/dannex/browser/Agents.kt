package ke.co.kavangi.dannex.browser

/** How the browser names itself to sites, made from the web view's own name. Nothing of Android in here. */
object Agents {
    /**
     * [own] without the marks of a page shown inside another app: Dannex is the browser here, and
     * sites turn such pages away.
     */
    fun phone(own: String): String = own.replace("; wv)", ")").replace(Regex(" Version/[\\d.]+"), "")

    /** The same engine on a computer, for sites asked for their desktop pages. */
    fun desktop(own: String): String {
        val chrome = Regex("Chrome/[\\d.]+").find(own)?.value ?: "Chrome/120.0.0.0"
        return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) $chrome Safari/537.36"
    }
}

/** A `data:` address: a small file written out in the address itself. */
object DataUrl {
    /** Its type and its bytes, or null when it isn't one. */
    fun read(url: String): Pair<String, okio.ByteString>? {
        if (!url.startsWith("data:", ignoreCase = true)) return null
        val comma = url.indexOf(',')
        if (comma < 0) return null
        val head = url.substring(5, comma)
        val mime = head.substringBefore(';').trim().ifEmpty { "text/plain" }
        val text = ke.co.kavangi.dannex.naming.Naming.percentDecode(url.substring(comma + 1))
        val bytes = with(okio.ByteString) {
            if (head.split(';').any { it.trim().equals("base64", ignoreCase = true) }) text.filterNot { it.isWhitespace() }.decodeBase64()
            else text.encodeUtf8()
        } ?: return null
        return mime.lowercase() to bytes
    }
}
