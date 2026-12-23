package ke.co.kavangi.dannex.naming

/**
 * The address in what another app shared, found as the desktop finds it
 * (`crates/remote/src/share.rs`, ported exactly): YouTube puts its link in the text, a browser in
 * the address or the text, TikTok and WhatsApp in the text after a message. The first address
 * DDM downloads is taken, wherever it is.
 */
object Links {

    /** The longest address taken (as the desktop's `/api/add`). */
    const val MAX_URL = 8192

    /** The address to download: [url] when it is one, else the first in [text], then in [title]. */
    fun pick(title: String?, text: String?, url: String?): String? {
        val u = url.orEmpty().trim()
        if (downloadable(u)) return u
        return listOf(text.orEmpty(), title.orEmpty(), u).firstNotNullOfOrNull(::firstIn)
    }

    /** An address DDM downloads: http, https, ftp, ftps, or a magnet link. */
    fun downloadable(s: String): Boolean {
        if (s.isEmpty() || s.length > MAX_URL || s.any { it.isWhitespace() }) return false
        val lower = asciiLower(s)
        if (lower.startsWith("magnet:?")) return true
        return listOf("http://", "https://", "ftp://", "ftps://").any { p ->
            lower.startsWith(p) && lower.length > p.length && !lower.substring(p.length).startsWith('/')
        }
    }

    fun isMagnet(s: String): Boolean = s.trim().lowercase().startsWith("magnet:?")

    fun isHttp(s: String): Boolean {
        val l = s.trim().lowercase()
        return (l.startsWith("http://") || l.startsWith("https://")) && downloadable(s.trim())
    }

    /** Every downloadable address in [text], in its order, each once ("Add several"). */
    fun all(text: String): List<String> = addressesIn(text).distinct().toList()

    /** The first downloadable address in [text], cut where it ends. */
    private fun firstIn(text: String): String? = addressesIn(text).firstOrNull()

    private fun addressesIn(text: String): Sequence<String> = sequence {
        // ASCII only, so every index into it is one into [text] (as Rust's to_ascii_lowercase).
        val lower = asciiLower(text)
        val starts = listOf("https://", "http://", "magnet:?", "ftp://", "ftps://", "www.")
        val at = starts.flatMap { p ->
            generateSequence(lower.indexOf(p).takeIf { it >= 0 }) { prev ->
                lower.indexOf(p, prev + 1).takeIf { it >= 0 }
            }.toList()
        }.sorted()
        var past = 0
        for (i in at) {
            // Inside the last one (a redirect's `?to=https://…`), or a longer word (`xhttps://`):
            // not an address of its own.
            if (i < past) continue
            if (i > 0 && text[i - 1].isLetterOrDigit()) continue
            val rest = text.substring(i)
            val end = rest.indexOfFirst { it.isWhitespace() || it in "\"<>”`" }.let { if (it < 0) rest.length else it }
            var found = rest.substring(0, end).trimEnd('.', ',', ';', ':', '!', '?', '\'')
            while (found.endsWith(')') && found.count { it == '(' } < found.count { it == ')' }) {
                found = found.dropLast(1).trimEnd('.', ',', ';', ':', '!', '?')
            }
            val candidate = if (asciiLower(found).startsWith("www.")) "https://$found" else found
            if (downloadable(candidate)) {
                yield(candidate)
                past = i + found.length
            }
        }
    }

    private fun asciiLower(s: String): String = buildString(s.length) {
        for (c in s) append(if (c in 'A'..'Z') c + 32 else c)
    }

    /** A magnet link's display name (`dn=`), decoded. */
    fun magnetName(magnet: String): String? {
        val q = magnet.substringAfter('?', "")
        return q.split('&').firstOrNull { it.startsWith("dn=", ignoreCase = true) }
            ?.substring(3)?.let(Naming::decodeQueryValue)?.takeIf { it.isNotBlank() }
    }

    /** A magnet link's info hash (`xt=urn:btih:`), lowercase hex (40) or base32 (32) as given. */
    fun magnetHash(magnet: String): String? =
        Regex("""xt=urn:btih:([0-9a-zA-Z]{32,40})""").find(magnet)?.groupValues?.get(1)?.lowercase()
}
