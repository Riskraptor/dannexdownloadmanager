package ke.co.kavangi.dannex.video

import java.net.URI

/** Addresses as lists of pieces write them: relative ones completed, hosts compared. Sites' own spelling is kept. */
object Address {
    private val SCHEME = Regex("^[A-Za-z][A-Za-z0-9+.-]*:")

    /** [ref] as it is seen from [base] (RFC 3986), without changing a character of either. */
    fun join(base: String, ref: String): String {
        val r = ref.trim()
        if (SCHEME.containsMatchIn(r)) return r
        val scheme = base.substringBefore(':')
        val rest = base.substringAfter("://", "")
        if (rest.isEmpty()) return r
        if (r.startsWith("//")) return "$scheme:$r"
        val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
        val path = rest.substring(authority.length).substringBefore('#').substringBefore('?')
        val query = rest.substring(authority.length).substringBefore('#').substringAfter('?', "")
        val root = "$scheme://$authority"
        return when {
            r.isEmpty() -> root + path + if (query.isEmpty()) "" else "?$query"
            r.startsWith("/") -> root + dots(r)
            r.startsWith("?") -> root + path + r
            r.startsWith("#") -> root + path
            else -> root + dots(path.substringBeforeLast('/', "") + "/" + r)
        }
    }

    /** `.` and `..` worked out, in the path alone. */
    private fun dots(pathAndMore: String): String {
        val cut = pathAndMore.indexOfAny(charArrayOf('?', '#')).let { if (it < 0) pathAndMore.length else it }
        val path = pathAndMore.substring(0, cut)
        if ("/." !in path) return pathAndMore.substringBefore('#')
        val out = ArrayDeque<String>()
        val parts = path.split('/')
        for ((i, p) in parts.withIndex()) {
            val last = i == parts.lastIndex
            when (p) {
                "." -> if (last) out.addLast("")
                ".." -> {
                    if (out.size > 1) out.removeLast()
                    if (last) out.addLast("")
                }
                else -> out.addLast(p)
            }
        }
        return out.joinToString("/") + pathAndMore.substring(cut).substringBefore('#')
    }

    /** The host of [url], lowercase, without a port or a name before it. */
    fun host(url: String): String? {
        val rest = url.substringAfter("://", "").takeWhile { it != '/' && it != '?' && it != '#' }.substringAfterLast('@')
        val h = if (rest.startsWith('[')) rest.substringBefore(']') + "]" else rest.substringBefore(':')
        return h.lowercase().takeIf { it.isNotEmpty() }
    }

    /**
     * The name cookies given to [url]'s page belong to: its own host, and what is under it. Not the
     * name above it: `m.video.example` is video.example's, but `m.github.io` is one person's and
     * github.io everybody's. Which is which takes the list of endings people register names under.
     */
    fun cookieSite(url: String): String? = host(url)

    /** Whether the cookies of [site]'s page may go to [url]: the same site, and never from a secure address to one that isn't. */
    fun sameSite(url: String, site: String): Boolean {
        val a = host(url) ?: return false
        val b = cookieSite(site) ?: return false
        return (a == b || a.endsWith(".$b")) && (secure(url) || !secure(site))
    }

    fun secure(url: String): Boolean = url.startsWith("https://", true)

    /** A web address a program can be given: http(s), one line, no control characters. */
    fun valid(url: String): Boolean = (url.startsWith("https://", true) || url.startsWith("http://", true)) && url.length < 16_384 &&
        url.none { it < ' ' || it == '\u007f' } && host(url) != null

    /** What [url]'s page is known by: one video's addresses (`youtu.be/…`, `watch?v=…&t=90`) are one. */
    fun key(url: String): String {
        val plain = url.trim().substringBefore('#')
        val u = runCatching { URI(plain) }.getOrNull() ?: return plain
        val h = u.host?.lowercase()?.removePrefix("www.")?.removePrefix("m.") ?: return plain
        val path = u.rawPath.orEmpty()
        val video = when {
            h == "youtu.be" -> path.trim('/')
            h != "youtube.com" && h != "music.youtube.com" -> null
            path == "/watch" -> u.rawQuery?.split('&')?.firstOrNull { it.startsWith("v=") }?.substringAfter('=')
            path.startsWith("/shorts/") || path.startsWith("/live/") -> path.split('/').getOrNull(2)
            else -> null
        }?.takeIf { it.isNotEmpty() }
        if (video != null) return "youtube:$video"
        return h + path.trimEnd('/') + (u.rawQuery?.let { "?$it" } ?: "")
    }

    /** The playlist a video was opened from (`watch?v=…&list=…`), as the list's own page; null when there is none. */
    fun listOf(url: String): String? {
        val u = runCatching { URI(url.trim()) }.getOrNull() ?: return null
        val h = u.host?.lowercase()?.removePrefix("www.")?.removePrefix("m.") ?: return null
        if (h != "youtube.com" && h != "music.youtube.com" && h != "youtu.be") return null
        if (u.rawPath == "/playlist") return null
        val id = u.rawQuery?.split('&')?.firstOrNull { it.startsWith("list=") }?.substringAfter('=')?.takeIf { it.isNotEmpty() } ?: return null
        // A mix is made for one person as it plays: it has no page and no end.
        if (id.startsWith("RD") || id == "WL" || id == "LL") return null
        return "https://www.youtube.com/playlist?list=$id"
    }
}
