package ke.co.kavangi.dannex.remote

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.io.File

/**
 * Where a paired computer is found now (its `GET /api/reach`): its iroh NodeId, its relay and
 * its direct addresses, and the remote control's addresses on its local network.
 */
@Serializable
data class ReachAnswer(
    val node: String? = null,
    val relay: String? = null,
    val addrs: List<String> = emptyList(),
    val home: List<String> = emptyList(),
) {
    /** What the tunnel dials, one a line: the relay's address, then each direct one. */
    fun known(): String = (listOfNotNull(relay) + addrs).joinToString("\n")

    /** The remote control's addresses other than [host]:[port] (the one kept), as host and port. */
    fun homeElsewhere(host: String, port: Int): List<Pair<String, Int>> =
        home.mapNotNull(::hostPort).filterNot { (h, p) -> p == port && h.trim('[', ']').equals(host.trim('[', ']'), ignoreCase = true) }

    companion object {
        /** `1.2.3.4:80` or `[fd00::5]:80` as host and port; null for anything else. */
        fun hostPort(s: String): Pair<String, Int>? {
            val i = s.lastIndexOf(':')
            if (i <= 0) return null
            val port = s.substring(i + 1).toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val host = s.substring(0, i)
            val bare = host.removePrefix("[").removeSuffix("]")
            if (bare.isEmpty() || (bare.contains(':') && !host.startsWith("["))) return null
            return bare to port
        }
    }
}

/**
 * Where each paired computer is found, as it last said (kept across starts): the tunnel dials its
 * whole address as given, with no address lookup (which the computer may fail to feed for hours
 * on a lossy network), and at home its other addresses are tried when the one kept stops
 * answering. [file] null: kept in memory only (tests).
 */
class ReachBook(private val file: File?) {

    @Serializable
    data class Entry(val computer: String, val where: ReachAnswer, val at: Long)

    private val lock = Any()
    private var entries: List<Entry> = load()

    fun get(id: String): ReachAnswer? = synchronized(lock) { entries.firstOrNull { it.computer == id }?.where }

    /** When computer [id] last said where it is (0: never). */
    fun at(id: String): Long = synchronized(lock) { entries.firstOrNull { it.computer == id }?.at ?: 0 }

    /** Keeps what computer [id] said; whether it differs from what was kept. */
    fun put(id: String, where: ReachAnswer, at: Long): Boolean = synchronized(lock) {
        val changed = get(id) != where
        entries = entries.filterNot { it.computer == id } + Entry(id, where, at)
        save()
        changed
    }

    fun drop(id: String) = synchronized(lock) {
        entries = entries.filterNot { it.computer == id }
        save()
    }

    private fun load(): List<Entry> = file?.let { f ->
        runCatching { RemoteJson.decodeFromString(ListSerializer(Entry.serializer()), f.readText()) }.getOrNull()
    } ?: emptyList()

    private fun save() {
        val f = file ?: return
        runCatching {
            val tmp = File(f.parentFile, f.name + ".new")
            tmp.writeText(RemoteJson.encodeToString(ListSerializer(Entry.serializer()), entries))
            // Android replaces the file; a system that won't has the old one removed first.
            if (!tmp.renameTo(f)) {
                f.delete()
                tmp.renameTo(f)
            }
        }
    }
}
