package ke.co.kavangi.dannex.naming

import java.net.URI

/**
 * A page's or a player's title made a file name people like to read, on any site, exactly as
 * the desktop makes it (`crates/engine/src/naming/titles.rs`): the site's own name at either end
 * comes off ("Jeje | Boomplay Music", "Song - YouTube"), and the page's words ("Search: …",
 * "… MP3 Download & Lyrics"); characters a file system refuses become readable ("Artist: Song"
 * is "Artist - Song", "AC/DC" is "AC-DC"), never `_`.
 */
object Titles {

    private val SEPARATORS = listOf(" | ", " - ", " – ", " — ", " · ", " • ", " :: ", " » ", " « ")

    private val KNOWN_SITES = listOf(
        "youtube", "soundcloud", "vimeo", "dailymotion", "facebook", "instagram", "tiktok", "twitter",
        "spotify", "audiomack", "boomplay", "mdundo", "deezer", "bandcamp", "twitch", "reddit", "rumble",
        "bilibili",
    )

    private val PAGE_PREFIXES = listOf(
        "search results for", "search:", "search -", "watch:", "listen:", "download:", "video:", "audio:",
        "now playing:",
    )

    private val PAGE_VERBS = listOf("listen to ", "stream ", "watch ", "download ")

    private val PAGE_WORDS = listOf(
        "mp3 download", "download mp3", "free mp3", "mp4 download", "video download", "audio download",
        "free download", "download free", "lyrics download", "songs download", "song download",
        "full album download",
    )

    private val DANGLING = listOf("songs", "song", "audio", "video", "new", "latest", "free")

    /** Letters and digits only, lowercase: how two spellings of a name compare. */
    private fun letters(s: String): String = buildString {
        for (c in s) if (c.isLetterOrDigit()) append(c.lowercase())
    }

    private fun words(s: String): List<String> {
        val out = mutableListOf<String>()
        val cur = StringBuilder()
        for (c in s) {
            if (c.isWhitespace()) {
                if (cur.isNotEmpty()) out += cur.toString()
                cur.setLength(0)
            } else {
                cur.append(c)
            }
        }
        if (cur.isNotEmpty()) out += cur.toString()
        return out
    }

    private fun asciiLower(s: String): String = buildString(s.length) {
        for (c in s) append(if (c in 'A'..'Z') c + 32 else c)
    }

    /** The site's own word in [page]'s host: `boomplay` for www.boomplay.com, `bbc` for www.bbc.co.uk. */
    internal fun siteWord(page: String): String? {
        val host = runCatching { URI(page.trim()).host }.getOrNull()?.lowercase() ?: return null
        if (host.startsWith('[') || Regex("""^\d{1,3}(\.\d{1,3}){3}$""").matches(host)) return null
        val labels = host.split('.').filter { it.isNotEmpty() }.toMutableList()
        if (labels.isEmpty()) return null
        val tld = labels.removeAt(labels.lastIndex)
        if (tld.length == 2 && labels.size >= 2 &&
            labels.last() in setOf("co", "com", "org", "net", "ac", "gov", "edu", "or", "ne", "go")
        ) {
            labels.removeAt(labels.lastIndex)
        }
        val word = letters(labels.lastOrNull() ?: return null)
        return word.takeIf { it.length >= 3 }
    }

    /** Whether part [p] of a title names the site: a few words holding its name. */
    private fun namesSite(p: String, site: String?): Boolean {
        if (words(p).size > 6) return false
        val l = letters(p)
        return (site != null && l.contains(site)) || KNOWN_SITES.any { l.contains(it) }
    }

    /** [title] cut at its separators: its parts, each with the separator before it. */
    private fun parts(title: String): MutableList<Pair<String, String>> {
        val out = mutableListOf<Pair<String, String>>()
        var rest = title
        var sep = ""
        while (true) {
            val next = SEPARATORS.mapNotNull { s -> rest.indexOf(s).takeIf { it >= 0 }?.let { it to s } }
                .minByOrNull { it.first }
            if (next == null) {
                out += sep to rest
                return out
            }
            out += sep to rest.substring(0, next.first)
            sep = next.second
            rest = rest.substring(next.first + next.second.length)
        }
    }

    /** [s] without [prefix] (ASCII case aside) and the punctuation after it, when something follows. */
    private fun stripPrefix(s: String, prefix: String): String? {
        if (s.length < prefix.length || asciiLower(s.substring(0, prefix.length)) != prefix) return null
        val rest = s.substring(prefix.length).trimStart(' ', ':', '-', '|', '–', '—')
        return rest.takeIf { it.isNotBlank() }
    }

    /** [s] cut where a page's own words start, when something comes before them. */
    private fun cutPageWords(s: String): String {
        val lower = asciiLower(s)
        var at: Int? = null
        for (w in PAGE_WORDS) {
            var i = lower.indexOf(w)
            while (i >= 0) {
                val before = if (i > 0) lower[i - 1] else null
                val after = lower.getOrNull(i + w.length)
                if (i > 0 && before?.isLetterOrDigit() != true && after?.isLetterOrDigit() != true) {
                    if (at == null || i < at) at = i
                    break
                }
                i = lower.indexOf(w, i + 1)
            }
        }
        val cut = at ?: return s
        val trimEnd1 = { t: String -> t.trimEnd { it.isWhitespace() || ",-–—|:&+(".indexOf(it) >= 0 } }
        val trimEnd2 = { t: String -> t.trimEnd { it.isWhitespace() || ",-–—|:&+".indexOf(it) >= 0 } }
        var kept = trimEnd1(s.substring(0, cut))
        while (true) {
            val sp = kept.lastIndexOf(' ')
            if (sp < 0) break
            val last = kept.substring(sp + 1)
            if (DANGLING.none { it == asciiLower(last) }) break
            kept = trimEnd2(kept.substring(0, sp))
        }
        return if (kept.isBlank()) s else kept
    }

    /** Characters a file system refuses, made readable. */
    private fun readable(input: String): String {
        val s = input.replace(": ", " - ").replace(" / ", " - ").replace(" \\ ", " - ").replace("|", " - ")
        val mapped = buildString {
            for (c in s) {
                if ("?*<>".indexOf(c) >= 0) continue
                append(
                    when (c) {
                        ':', '/', '\\' -> '-'
                        '"' -> '\''
                        else -> c
                    },
                )
            }
        }
        var out = words(mapped).joinToString(" ")
        while (out.contains(" - - ")) out = out.replace(" - - ", " - ")
        return out.trim { it == '-' || it == '–' || it == '—' || it.isWhitespace() }
    }

    /**
     * [title] (a page's, a player's, a video site's) as a file name without its extension, for
     * a file found on [page]: the site's name and the page's words off, readable, safe.
     */
    fun niceTitle(title: String, page: String? = null): String {
        val t = words(title).joinToString(" ")
        val site = page?.let(::siteWord)
        val ps = parts(t)
        var siteGone = false
        while (ps.size > 1 && namesSite(ps.last().second, site)) {
            ps.removeAt(ps.lastIndex)
            siteGone = true
        }
        while (ps.size > 1 && namesSite(ps[0].second, site)) {
            ps.removeAt(0)
            ps[0] = "" to ps[0].second
            siteGone = true
        }
        var joined = ps.joinToString("") { (sep, p) -> sep + p }
        val on = asciiLower(joined).lastIndexOf(" on ")
        if (on > 0 && namesSite(joined.substring(on + 4), site)) {
            joined = joined.substring(0, on)
            siteGone = true
        }
        var s = joined
        for (p in PAGE_PREFIXES) stripPrefix(s, p)?.let { s = it }
        if (siteGone) for (p in PAGE_VERBS) stripPrefix(s, p)?.let { s = it }
        return Naming.sanitize(readable(cutPageWords(s)))
    }
}
