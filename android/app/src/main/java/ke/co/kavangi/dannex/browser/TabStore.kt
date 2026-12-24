package ke.co.kavangi.dannex.browser

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File

/** A tab as it is kept over a restart: where it was, never what it held. Private tabs are never written. */
@Serializable
data class TabRecord(
    val id: Long,
    val url: String = "",
    val title: String = "",
    /** The tab it was opened from: closing it goes back there. */
    val parent: Long? = null,
    /** When it was last looked at. */
    val at: Long = 0,
)

@Serializable
data class TabsRecord(
    val tabs: List<TabRecord> = emptyList(),
    val current: Long? = null,
    /** The last ones closed, newest first (Reopen closed tab). */
    val closed: List<TabRecord> = emptyList(),
)

/** The tabs' file: small, written whole beside itself and put in its place, so a stop in between loses nothing. */
class TabStore(private val file: File) {
    private val json = Json { ignoreUnknownKeys = true }

    /** The tabs of the last time; none when there were none, or the file can't be read. */
    fun read(): TabsRecord {
        if (!file.exists() || file.length() > MAX_BYTES) return TabsRecord()
        val r = runCatching { json.decodeFromString(TabsRecord.serializer(), file.readText()) }.getOrNull() ?: return TabsRecord()
        val tabs = r.tabs.filter { it.url.isEmpty() || Address.isWeb(it.url) }.distinctBy { it.id }.take(MAX_TABS)
        return TabsRecord(
            tabs = tabs,
            current = r.current?.takeIf { c -> tabs.any { it.id == c } },
            closed = r.closed.filter { Address.isWeb(it.url) }.take(MAX_CLOSED),
        )
    }

    @Synchronized
    fun write(r: TabsRecord) {
        runCatching {
            file.parentFile?.mkdirs()
            val next = File(file.path + ".new")
            next.writeText(json.encodeToString(TabsRecord.serializer(), trimmed(r)))
            if (!next.renameTo(file)) {
                file.delete()
                next.renameTo(file)
            }
        }
    }

    /** Within the limits, the tabs looked at last kept, in their own order. */
    private fun trimmed(r: TabsRecord): TabsRecord {
        val keep = if (r.tabs.size <= MAX_TABS) r.tabs else {
            val newest = r.tabs.sortedWith(compareByDescending<TabRecord> { it.id == r.current }.thenByDescending { it.at }).take(MAX_TABS).map { it.id }.toSet()
            r.tabs.filter { it.id in newest }
        }
        return r.copy(
            tabs = keep.map { it.copy(title = it.title.take(MAX_TITLE), url = if (it.url.length > MAX_URL) "" else it.url) },
            closed = r.closed.filter { it.url.length <= MAX_URL }.take(MAX_CLOSED).map { it.copy(title = it.title.take(MAX_TITLE)) },
        )
    }

    companion object {
        const val MAX_TABS = 300
        const val MAX_CLOSED = 25
        const val MAX_URL = 8_192
        private const val MAX_TITLE = 300
        private const val MAX_BYTES = 8L * 1024 * 1024
    }
}

/** What happens to the choice of tab as tabs come and go (which one shows next). */
object TabOrder {
    /**
     * The tab to show once [closing] is closed: the one it was opened from, else its neighbour
     * after it, else the one before it; null when none is left.
     */
    fun after(closing: Long, parent: Long?, order: List<Long>): Long? {
        val rest = order - closing
        if (rest.isEmpty()) return null
        if (parent != null && parent in rest) return parent
        val i = order.indexOf(closing)
        return rest[i.coerceIn(0, rest.lastIndex)]
    }

    /** Where a tab opened from [opener] goes: right after it and the ones it opened before. */
    fun place(opener: Long?, order: List<Pair<Long, Long?>>): Int {
        val at = order.indexOfFirst { it.first == opener }
        if (opener == null || at < 0) return order.size
        var i = at + 1
        while (i < order.size && order[i].second == opener) i++
        return i
    }
}
