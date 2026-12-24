package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/** What an address turned out to be, asked before it is downloaded. */
data class Look(
    val state: State,
    /** The file's name: the server's once it answered, until then the address's. */
    val name: String,
    /** Its size; -1 when the server doesn't say. */
    val size: Long = -1,
    val problem: Problem? = null,
    /** Of a post, its videos; of a list, its videos when it says (0: one, or not told). */
    val count: Int = 0,
    /** A broadcast that is on now: recorded. */
    val live: Boolean = false,
    /** It failed for a while only (no network, a busy site): looked at again on a tap, and when the network is back. */
    val again: Boolean = false,
) {
    enum class State {
        LOOKING,
        READY,

        /** A magnet link: what is in it is known once it is added. */
        MAGNET,

        /** A web page, not a file. */
        PAGE,

        /** It can't be downloaded: [problem] says why; null: the phone doesn't know this kind of address. */
        BAD,

        /** A video's page (or a post's) the phone looked at: [name] its title, [size] the usual choice's; saved as that. */
        VIDEO,

        /** A playlist or a channel: never ticked, opened on its own to choose from it. */
        LIST,
    }

    /** Worth adding. A server that didn't answer may answer later: the download then tries again as any. */
    val usable: Boolean get() = state == State.LOOKING || state == State.READY || state == State.MAGNET || state == State.VIDEO
}

/**
 * Looks at addresses before they are added ("Add several"): the file's name and size from the
 * server, one byte asked of each. Each address is asked once however often the list changes, a
 * few at a time.
 */
class Looks(http: OkHttpClient, private val userAgent: String) {
    private val client = http.newBuilder().callTimeout(20, TimeUnit.SECONDS).build()
    private val known = ConcurrentHashMap<String, Look>()
    private val asking = ConcurrentHashMap<String, Mutex>()
    private val turn = Semaphore(AT_ONCE)

    /** What is known of [url] without asking anyone. */
    fun first(url: String): Look = known[url] ?: when {
        Links.isMagnet(url) -> Look(Look.State.MAGNET, Links.magnetName(url) ?: Links.magnetHash(url) ?: "magnet")
        !Links.isHttp(url) -> Look(Look.State.BAD, Naming.fileName(null, url))
        else -> Look(Look.State.LOOKING, Naming.fileName(null, url))
    }

    suspend fun look(url: String): Look {
        val before = first(url)
        if (before.state != Look.State.LOOKING) return before
        // Who asks for the same address meanwhile waits for that answer, and holds no turn while waiting.
        return asking.getOrPut(url) { Mutex() }.withLock {
            known[url] ?: turn.withPermit { runInterruptible(Dispatchers.IO) { ask(url, before.name) } }.also { known[url] = it }
        }
    }

    private fun ask(url: String, named: String): Look = try {
        val request = Request.Builder().url(url).header("User-Agent", userAgent).header("Accept-Encoding", "identity").header("Range", "bytes=0-0").build()
        client.newCall(request).execute().use { res ->
            when {
                // An empty file has no first byte to give.
                res.code == 416 -> Look(Look.State.READY, named, ContentRange.of(res.header("Content-Range"))?.total ?: -1)
                !res.isSuccessful -> Look(Look.State.BAD, named, problem = Problem.ofStatus(res.code))
                else -> {
                    val given = res.header("Content-Disposition")?.let(Naming::dispositionName)?.let { Naming.sanitize(it.split('/', '\\').last()) }
                    val type = res.header("Content-Type")?.substringBefore(';')?.trim()?.lowercase()
                    val page = type == "text/html" || type == "application/xhtml+xml"
                    if (page && given == null && !named.lowercase().let { it.endsWith(".html") || it.endsWith(".htm") }) {
                        Look(Look.State.PAGE, named)
                    } else {
                        val base = given ?: named.takeIf { it != "download" } ?: Naming.fileName(null, res.request.url.toString())
                        val size = if (res.code == 206) ContentRange.of(res.header("Content-Range"))?.total ?: -1 else res.body.contentLength()
                        Look(Look.State.READY, Types.typed(base, type), size)
                    }
                }
            }
        }
    } catch (_: IOException) {
        Look(Look.State.READY, named, problem = Problem.NETWORK)
    }

    companion object {
        const val AT_ONCE = 4
    }
}
