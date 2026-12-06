package ke.co.kavangi.dannex.ui.settings

import java.text.Normalizer
import java.util.Locale

/**
 * Settings' search: a setting is found when every word typed is in its title, its section's or
 * group's name or its summary, case and accents aside ("wifi" finds "Wi-Fi only", "telechargement"
 * finds "Téléchargement"); those whose title starts with what was typed come first.
 */
object SettingsSearch {
    private val marks = Regex("\\p{M}+")
    private val joiners = Regex("[-‐‑_.’'·]")
    private val spaces = Regex("\\s+")

    /** [s] as compared: no accents, no case, no hyphens or dots inside words. */
    fun fold(s: String): String = Normalizer.normalize(s, Normalizer.Form.NFD).replace(marks, "").replace(joiners, "").lowercase(Locale.ROOT)

    private fun words(query: String) = fold(query).split(spaces).filter { it.isNotEmpty() }

    /** Whether every word of [query] is somewhere in [texts]. */
    fun matches(query: String, texts: List<String>): Boolean {
        val words = words(query)
        if (words.isEmpty()) return false
        val hay = texts.joinToString(" ") { fold(it) }
        return words.all { hay.contains(it) }
    }

    /**
     * The settings of [items] that [query] finds (in their title, section, group or summary, as
     * [text] reads each string), best first; those ranked alike keep their order in [items].
     */
    internal fun find(query: String, items: List<Item>, text: (Int) -> String): List<Item> =
        if (query.isBlank()) {
            emptyList()
        } else {
            items.filter { i -> matches(query, listOf(text(i.title), text(i.section), text(i.cat.title)) + i.words.map(text)) }
                .sortedBy { rank(query, text(it.title)) }
        }

    /** 0: [title] starts with the query; 1: a word of it does; 2: it has the query elsewhere; 3: only the other texts do. */
    fun rank(query: String, title: String): Int {
        val q = words(query).joinToString(" ")
        val t = fold(title)
        return when {
            t.startsWith(q) -> 0
            t.split(spaces).any { it.startsWith(q) } -> 1
            t.contains(q) -> 2
            else -> 3
        }
    }
}
