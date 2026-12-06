package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.util.concurrent.atomic.AtomicLong

/** Why a download stopped without its file; stored as [code] in its row. */
enum class Problem(val code: String, val retry: Boolean) {
    NETWORK("network", true),
    SERVER("server", true),
    GONE("gone", false),
    DENIED("denied", false),
    DISK_FULL("disk-full", false),
    STORAGE("storage", false),
    CHANGED("changed", true),
    /** A web page came where a file was asked for: a video's page, a sign-in, an expired link's notice. */
    WEB_PAGE("web-page", false),

    /** Larger than the folder's format holds (a memory card formatted FAT32: 4 GB a file). */
    TOO_BIG("too-big", false),
    ;

    companion object {
        fun of(code: String?) = entries.firstOrNull { it.code == code }

        fun ofStatus(status: Int) = when (status) {
            404, 410 -> GONE
            401, 403 -> DENIED
            else -> SERVER
        }
    }
}

/** A download's progress while it runs (kept in memory, saved every few seconds); [finishing] while its file is put in place. */
data class Live(val done: Long, val size: Long, val speed: Long, val connections: Int, val finishing: Boolean = false)

/**
 * One download's transfer: several connections, each fetching a part of the file (byte
 * ranges) into the part file at its place; the parts' progress saved every few seconds (after
 * the file's data is on disk) so a stop, a crash or a reboot resumes exactly where it was; a
 * connection that finishes takes half of the largest part left. Ends with the file named as
 * the server names it, or a [Problem].
 */
class Transfer(
    /** Asked with every request (a computer's outbox: this phone's token). */
    private val headers: Map<String, String> = emptyMap(),
    private val http: OkHttpClient,
    private val limiter: SpeedLimiter,
    private val storage: DownloadFiles,
    private val userAgent: String,
    private val connections: Int,
    private val inUse: suspend (dir: String) -> Set<String>,
    private val report: (Live) -> Unit,
    private val persist: suspend (DownloadEntity) -> Unit,
) {
    sealed interface Outcome {
        data class Done(val item: DownloadEntity) : Outcome
        data class Failed(val problem: Problem, val item: DownloadEntity) : Outcome
    }

    private class HttpProblem(val status: Int) : IOException("HTTP $status")
    private class Changed : IOException("the file changed on the server")
    private class WebPage : IOException("a web page, not a file")

    /** The phone's storage failed (the folder took no file), not the network. */
    private class OnDisk(cause: IOException) : IOException(cause)

    private inline fun <T> onDisk(block: () -> T): T = try {
        block()
    } catch (e: DownloadFiles.NoRoom) {
        throw e
    } catch (e: IOException) {
        val m = e.message.orEmpty()
        if (m.contains("ENOSPC") || m.contains("No space left", true)) throw DownloadFiles.NoRoom(false, m)
        throw OnDisk(e)
    }

    private val lock = Any()
    private lateinit var parts: MutableList<Segment>
    private val total = AtomicLong()

    suspend fun run(start: DownloadEntity): Outcome = withContext(Dispatchers.IO) {
        var item = start
        val dir = File(item.dir).apply { mkdirs() }
        var channel: FileChannel? = null
        var part: DownloadFiles.Part? = null
        var first: Response? = null
        try {
            val known = Segments.decode(item.segments)
            val resuming = item.resumable && known.isNotEmpty() && storage.partExists(item)
            if (resuming) {
                parts = known.toMutableList()
            } else {
                // A fresh start: the first connection's answer names the file and gives its size,
                // and goes on fetching the first part.
                val res = open(item, 0, -1, null)
                first = res
                item = named(item, res, dir)
                parts = Segments.plan(item.size, if (item.resumable) connections else 1, item.resumable).toMutableList()
                item = item.copy(segments = Segments.encode(parts), done = 0)
            }
            val opened = onDisk { storage.openPart(item, fresh = !resuming) }
            item = opened.first
            part = opened.second
            if (!resuming || opened.first.partUri != start.partUri) persist(item)
            channel = part.channel
            // Room for the whole file, checked and set aside before a byte is written: a full
            // phone says so now, never halfway with a broken file.
            storage.reserve(item, part, item.size, Segments.done(parts))
            total.set(Segments.done(parts))
            item = pump(item, channel, first)
            first = null
            channel.force(true)
            part.close()
            part = null
            channel = null
            val done = Segments.done(parts)
            val size = if (item.size > 0) item.size else done
            report(Live(done, size, 0, 0, finishing = true))
            val saved = onDisk { storage.finish(item.copy(size = size), inUse(item.dir) - item.fileName.lowercase()) }
            Outcome.Done(
                item.copy(
                    fileName = saved.name, size = size, done = size, segments = Segments.encode(parts),
                    contentUri = saved.uri.toString(), finishedAt = System.currentTimeMillis(),
                    dir = saved.file?.parent ?: item.dir, partUri = null, destDir = null,
                ),
            )
        } catch (e: CancellationException) {
            throw e
        } catch (e: Changed) {
            // The file on the server is another one now: start it again from the beginning.
            runCatching { part?.close() }
            part = null
            channel = null
            storage.deletePart(item)
            Outcome.Failed(Problem.CHANGED, item.copy(segments = "[]", done = 0, size = -1, validator = null, partUri = null))
        } catch (e: DownloadFiles.NoRoom) {
            Outcome.Failed(if (e.tooBig) Problem.TOO_BIG else Problem.DISK_FULL, item)
        } catch (e: OnDisk) {
            Outcome.Failed(Problem.STORAGE, item)
        } catch (e: HttpProblem) {
            Outcome.Failed(Problem.ofStatus(e.status), item)
        } catch (e: WebPage) {
            Outcome.Failed(Problem.WEB_PAGE, item)
        } catch (e: IOException) {
            val full = e.message?.contains("ENOSPC") == true || e.message?.contains("No space left", true) == true
            val big = e.message?.contains("EFBIG") == true || e.message?.contains("File too large", true) == true
            Outcome.Failed(if (full) Problem.DISK_FULL else if (big) Problem.TOO_BIG else Problem.NETWORK, item)
        } catch (e: SecurityException) {
            Outcome.Failed(Problem.STORAGE, item)
        } finally {
            withContext(NonCancellable) {
                first?.close()
                channel?.let { ch ->
                    // Stopped (paused, the network gone, the app closed): what is on disk is saved.
                    runCatching { ch.force(false) }
                    if (this@Transfer::parts.isInitialized) {
                        val snapshot = synchronized(lock) { parts.toList() }
                        runCatching { persist(item.copy(segments = Segments.encode(snapshot), done = Segments.done(snapshot))) }
                    }
                }
                runCatching { part?.close() }
            }
        }
    }

    /** The request for bytes [from]..[to] (to -1: to the end), resumed only while [validator] holds. */
    private fun open(item: DownloadEntity, from: Long, to: Long, validator: String?): Response {
        val req = Request.Builder().url(item.finalUrl ?: item.url)
            .header("User-Agent", userAgent)
            // The bytes as they are on the server: their count is what the parts count.
            .header("Accept-Encoding", "identity")
            .header("Range", if (to >= 0) "bytes=$from-$to" else "bytes=$from-")
            .apply {
                item.referer?.let { header("Referer", it) }
                item.cookies?.takeIf { it.isNotBlank() }?.let { header("Cookie", it) }
                validator?.let { header("If-Range", it) }
                headers.forEach { (k, v) -> header(k, v) }
            }.build()
        val res = http.newCall(req).execute()
        if (!res.isSuccessful) {
            val code = res.code
            res.close()
            // A range the file no longer has: it changed.
            if (code == 416 && from > 0) throw Changed()
            throw HttpProblem(code)
        }
        return res
    }

    /** [item] named and sized from the server's first answer [res]. */
    private suspend fun named(item: DownloadEntity, res: Response, dir: File): DownloadEntity {
        val ranged = res.code == 206
        val size = if (ranged) {
            res.header("Content-Range")?.substringAfterLast('/')?.trim()?.toLongOrNull() ?: -1
        } else {
            res.body.contentLength()
        }
        val etag = res.header("ETag")?.takeUnless { it.startsWith("W/") }
        val validator = etag ?: res.header("Last-Modified")
        val mime = res.header("Content-Type")
        val finalUrl = res.request.url.toString()
        // As the desktop: the server's name, else the address's, with its type's extension.
        val serverName = res.header("Content-Disposition")?.let(Naming::dispositionName)
        // A web page where a file was asked for (a video's page, a sign-in, an expired link's
        // notice) isn't saved as an .html file: the download stops and says so. A page the address
        // names (…/page.html) or one the server sends as an attachment is a file like any other.
        val type = mime?.substringBefore(';')?.trim()?.lowercase()
        if (serverName == null && (type == "text/html" || type == "application/xhtml+xml") &&
            !Naming.fileName(null, item.url).lowercase().let { it.endsWith(".html") || it.endsWith(".htm") }
        ) {
            throw WebPage()
        }
        val base = if (serverName != null) Naming.sanitize(serverName.split('/', '\\').last()) else
            item.fileName.takeIf { it.isNotBlank() && it != "download" } ?: Naming.fileName(null, finalUrl)
        val wanted = Types.typed(base, mime)
        val name = if (wanted == item.fileName) wanted else storage.uniqueName(dir, wanted, inUse(item.dir) - item.fileName.lowercase())
        return item.copy(
            finalUrl = finalUrl, size = size, resumable = ranged && size > 0, validator = validator,
            mime = mime?.substringBefore(';')?.trim(), fileName = name,
        )
    }

    /** Fetch every part, [first] already answering for part 0 of a fresh start. */
    private suspend fun pump(start: DownloadEntity, channel: FileChannel, first: Response?): DownloadEntity = coroutineScope {
        var item = start
        val count = synchronized(lock) { parts.size }
        // The meter: speed shown twice a second, progress saved every 3 s (data on disk first).
        val meter = launch {
            var lastBytes = total.get()
            var lastAt = System.nanoTime()
            var speed = 0.0
            var lastSave = System.nanoTime()
            while (isActive) {
                delay(500)
                val now = System.nanoTime()
                val bytes = total.get()
                val instant = (bytes - lastBytes) * 1e9 / (now - lastAt).coerceAtLeast(1)
                speed = if (speed == 0.0) instant else speed * 0.6 + instant * 0.4
                lastBytes = bytes
                lastAt = now
                val active = synchronized(lock) { parts.count { !it.complete } }
                report(Live(bytes, item.size, speed.toLong(), active.coerceAtLeast(1)))
                if (now - lastSave > 3_000_000_000L) {
                    lastSave = now
                    runCatching { channel.force(false) }
                    val snapshot = synchronized(lock) { parts.toList() }
                    item = item.copy(segments = Segments.encode(snapshot), done = Segments.done(snapshot))
                    persist(item)
                }
            }
        }
        val workers = (0 until count).map { i ->
            launch { connection(item, channel, i, if (i == 0) first else null) }
        }
        workers.forEach { it.join() }
        meter.cancel()
        val snapshot = synchronized(lock) { parts.toList() }
        // A file of unknown size is complete when its one connection reached the end.
        if (!Segments.complete(snapshot)) throw IOException("the connection closed early")
        item.copy(segments = Segments.encode(snapshot), done = Segments.done(snapshot))
    }

    /** One connection: its part, then half of the largest part left, until none is left. */
    private suspend fun connection(item: DownloadEntity, channel: FileChannel, startIndex: Int, given: Response?) {
        var index = startIndex
        var res = given
        var failures = 0
        while (true) {
            val p = synchronized(lock) { parts[index] }
            if (!p.complete) {
                try {
                    val r = res ?: open(item, p.next, p.end, item.validator).also {
                        // Asked for a part, given the whole file: it is another file now.
                        if (it.code != 206 && p.next > 0) {
                            it.close()
                            throw Changed()
                        }
                    }
                    res = null
                    r.use { read(it, channel, index) }
                    failures = 0
                } catch (e: CancellationException) {
                    res?.close()
                    throw e
                } catch (e: Changed) {
                    throw e
                } catch (e: HttpProblem) {
                    if (e.status in 400..499 && e.status != 408 && e.status != 429) throw e
                    failures = retryOrThrow(item, failures, e)
                } catch (e: IOException) {
                    res = null
                    failures = retryOrThrow(item, failures, e)
                }
                continue
            }
            // This part is done: take half of the largest one left, if it is worth a connection.
            if (!item.resumable) return
            index = synchronized(lock) {
                val split = Segments.split(parts) ?: return
                parts.clear()
                parts.addAll(split.first)
                split.second
            }
        }
    }

    private suspend fun retryOrThrow(item: DownloadEntity, failures: Int, e: IOException): Int {
        // Without ranges nothing can be resumed: the whole download fails and starts over.
        if (!item.resumable || failures + 1 > CONNECTION_RETRIES) throw e
        delay(Backoff.after(failures + 1).coerceAtMost(8_000))
        return failures + 1
    }

    /** Copy [res]'s body into part [index]'s place, as far as the part goes (it may shrink). */
    private suspend fun read(res: Response, channel: FileChannel, index: Int) {
        val source = res.body.byteStream()
        val buf = ByteArray(BUFFER)
        while (true) {
            val n = source.read(buf)
            if (n < 0) {
                synchronized(lock) {
                    val p = parts[index]
                    // The end of a file whose size wasn't known: its one part is complete.
                    if (p.end < 0) parts[index] = p.copy(end = p.next - 1)
                }
                return
            }
            val (at, allowed) = synchronized(lock) {
                val p = parts[index]
                p.next to if (p.end < 0) n.toLong() else minOf(n.toLong(), p.end - p.next + 1)
            }
            if (allowed <= 0) return
            limiter.take(allowed.toInt())
            var written = 0
            val bb = ByteBuffer.wrap(buf, 0, allowed.toInt())
            while (bb.hasRemaining()) written += channel.write(bb, at + written)
            synchronized(lock) {
                val p = parts[index]
                parts[index] = p.copy(done = p.done + allowed)
            }
            total.addAndGet(allowed)
            if (allowed < n) return
        }
    }

    companion object {
        const val BUFFER = 64 * 1024
        const val CONNECTION_RETRIES = 6
    }
}
