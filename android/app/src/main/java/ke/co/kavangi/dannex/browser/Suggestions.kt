package ke.co.kavangi.dannex.browser

import java.util.concurrent.TimeUnit

/** A page the phone remembers: visited, or kept as a bookmark. */
data class Known(
    val url: String,
    val title: String,
    /** When it was last opened (0: never, a bookmark only). */
    val at: Long = 0,
    val count: Int = 0,
    val bookmark: Boolean = false,
)

/** What the address field offers while typing: from history and bookmarks alone, nothing is asked of any site. */
object Suggestions {
    const val MOST = 6

    /** The best of [known] for [typed], best first. Each page once, a bookmark standing for its visits too. */
    fun of(typed: String, known: List<Known>, now: Long, limit: Int = MOST): List<Known> {
        val words = typed.trim().lowercase().removePrefix("https://").removePrefix("http://").removePrefix("www.")
            .split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (words.isEmpty()) return emptyList()
        return known.mapNotNull { k -> score(words, k, now)?.let { it to k } }
            .sortedWith(compareByDescending<Pair<Double, Known>> { it.first }.thenByDescending { it.second.at })
            .map { it.second }
            .fold(LinkedHashMap<String, Known>()) { seen, k ->
                val key = k.url.substringBefore('#').trimEnd('/').substringAfter("://").removePrefix("www.")
                val had = seen[key]
                seen[key] = if (had == null) k else had.copy(bookmark = had.bookmark || k.bookmark, title = had.title.ifBlank { k.title })
                seen
            }.values.take(limit)
    }

    /** How well [k] answers [words]: every word must be somewhere in it. */
    private fun score(words: List<String>, k: Known, now: Long): Double? {
        val host = Address.host(k.url).orEmpty()
        val url = k.url.lowercase()
        val title = k.title.lowercase()
        var s = 0.0
        for (w in words) {
            s += when {
                host.startsWith(w) -> 60.0
                host.contains(".$w") -> 45.0
                title.startsWith(w) -> 40.0
                title.split(' ', '-', '_', '/', ':', '(', '|').any { it.startsWith(w) } -> 32.0
                host.contains(w) -> 24.0
                title.contains(w) -> 14.0
                url.contains(w) -> 10.0
                else -> return null
            }
        }
        s /= words.size
        if (k.bookmark) s += 12
        s += minOf(k.count, 30) * 0.6
        if (k.at > 0) {
            val days = TimeUnit.MILLISECONDS.toDays((now - k.at).coerceAtLeast(0))
            s += (14 - days).coerceIn(0, 14).toDouble()
        }
        // The site itself before its pages, when both answer.
        if (k.url.substringAfter("://").trimEnd('/').none { it == '/' }) s += 6
        return s
    }
}

/** A site on the start page: its best page, how often it was opened. */
data class TopSite(val host: String, val url: String, val title: String, val visits: Int)

object TopSites {
    /** The sites opened most of [visits], lately weighing more; sites of [without] (bookmarked already) left out. */
    fun of(visits: List<Known>, now: Long, limit: Int, without: Set<String> = emptySet()): List<TopSite> =
        visits.groupBy { Address.host(it.url) }
            .mapNotNull { (host, pages) ->
                if (host == null || host in without) return@mapNotNull null
                val weight = pages.sumOf { p ->
                    val weeks = (now - p.at).coerceAtLeast(0) / TimeUnit.DAYS.toMillis(7)
                    p.count.toDouble() / (1 + weeks)
                }
                // Its front page when that was opened, else the page opened most.
                val front = pages.firstOrNull { it.url.substringAfter("://").trimEnd('/').none { c -> c == '/' || c == '?' } }
                val best = front ?: pages.maxBy { it.count }
                weight to TopSite(host, front?.url ?: (Address.origin(best.url) + "/"), front?.title?.ifBlank { null } ?: host, pages.sumOf { it.count })
            }
            .filter { it.second.visits >= 2 }
            .sortedByDescending { it.first }
            .take(limit)
            .map { it.second }
}
