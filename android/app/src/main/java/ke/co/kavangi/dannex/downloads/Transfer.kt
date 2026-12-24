package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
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

    /** A video encrypted with a protection system (DRM): never attempted. */
    PROTECTED("protected", false),

    /** A video whose picture and sound are kinds no file on the phone holds together. */
    NO_JOIN("no-join", false),

    /** A video its site shows only to people signed in there. */
    SIGN_IN("sign-in", false),

    /** A site that had enough of this phone's network for now. */
    SITE_BUSY("site-busy", true),

    /** A video no longer found on its page. */
    NO_VIDEO("no-video", false),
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
data class Live(
    val done: Long,
    val size: Long,
    val speed: Long,
    val connections: Int,
    val finishing: Boolean = false,
    /** What each of its connections has. */
    val parts: List<Segment> = emptyList(),
    /** What a video's download does when it isn't simply fetching bytes. */
    val step: Step? = null,
    /** How much of a live broadcast is recorded, in ms. */
    val recorded: Long = 0,
) {
    enum class Step {
        /** Its addresses are looked up on its page. */
        LOOKING,

        /** A live broadcast is recorded until it ends or is stopped. */
        RECORDING,

        /** Its picture and sound, or its pieces, are put together. */
        JOINING,
    }
}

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
    /** How often the phone moved to another network so far: a connection the move ended isn't one that failed. */
    private val moves: () -> Int = { 0 },
    /** Whether bytes may be asked for now (Wi-Fi only, and the phone just went over to mobile data: no). */
    private val allowed: () -> Boolean = { true },
    /** The wait before a connection's try [n] after failures in a row. */
    private val backoff: (Int) -> Long = { Backoff.after(it).coerceAtMost(8_000) },
    /** The download has a name of its own (a video's title): the server's isn't taken instead. */
    private val keepName: Boolean = false,
    /** The most bytes one request asks for (a site that slows down larger ones); 0: no limit. */
    private val rangeMax: Long = 0,
) {
    private val calls = Calls()

    sealed interface Outcome {
        data class Done(val item: DownloadEntity) : Outcome
        data class Failed(val problem: Problem, val item: DownloadEntity) : Outcome
    }

    private class HttpProblem(val status: Int) : IOException("HTTP $status")
    private class Changed : IOException("the file changed on the server")
    private class WebPage : IOException("a web page, not a file")

    /** The phone's storage failed (the folder took no file), not the network. */
    private class OnDisk(cause: IOException) : IOException(cause)

    /** What the phone's storage does: its failures told apart from the network's, never tried again as if the line had dropped. */
    private inline fun <T> onDisk(block: () -> T): T = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: java.nio.channels.ClosedByInterruptException) {
        throw e
    } catch (e: DownloadFiles.NoRoom) {
        throw e
    } catch (e: IOException) {
        val m = e.message.orEmpty()
        if (m.contains("ENOSPC") || m.contains("No space left", true)) throw DownloadFiles.NoRoom(false, m)
        if (m.contains("EFBIG") || m.contains("File too large", true)) throw DownloadFiles.NoRoom(true, m)
        throw OnDisk(e)
    } catch (e: RuntimeException) {
        // A folder picked with Android's picker answers through another app, which throws what it
        // likes when its card is out or DDM's permission was taken back.
        throw OnDisk(IOException(e))
    }

    private val lock = Any()
    private lateinit var parts: MutableList<Segment>
    private val total = AtomicLong()

    suspend fun run(start: DownloadEntity): Outcome = withContext(Dispatchers.IO) { calls.during { transfer(start) } }

    private suspend fun transfer(start: DownloadEntity): Outcome = coroutineScope {
        var item = start
        val dir = File(item.dir).apply { mkdirs() }
        var channel: FileChannel? = null
        var part: DownloadFiles.Part? = null
        var first: Response? = null
        try {
            val known = Segments.decode(item.segments)
            val begun = item.resumable && known.isNotEmpty() && Segments.done(known) > 0
            val there = onDisk { storage.partExists(item) }
            // The card is out, or the folder's permission was taken back: what was downloaded is
            // still there for when it returns, so nothing is started over.
            if (begun && !there && !onDisk { storage.reachable(item) }) throw OnDisk(IOException("the part's folder is out of reach"))
            val resuming = item.resumable && known.isNotEmpty() && there
            if (resuming) {
                parts = known.toMutableList()
            } else {
                // A fresh start: the first connection's answer names the file and gives its size,
                // and goes on fetching the first part.
                val res = open(item, 0, -1, null)
                first = res
                item = named(item, res, dir)
                // Asked for a first stretch only, and not told how long the file is: its end wouldn't be known.
                if (rangeMax > 0 && res.code == 206 && item.size <= 0) throw IOException("a part of a file of unknown size")
                val several = item.resumable && !onDisk { storage.inOrder(item) }
                parts = Segments.plan(item.size, if (several) connections else 1, item.resumable).toMutableList()
                item = item.copy(segments = Segments.encode(parts), done = 0)
            }
            val opened = onDisk { storage.openPart(item, fresh = !resuming, inUse(item.dir) - item.fileName.lowercase()) }
            item = opened.first
            part = opened.second
            if (!resuming || opened.first.partUri != start.partUri) persist(item)
            channel = part.channel
            // Room for the whole file, checked and set aside before a byte is written: a full
            // phone says so now, never halfway with a broken file.
            onDisk { storage.reserve(item, part, item.size, Segments.done(parts)) }
            total.set(Segments.done(parts))
            item = pump(item, channel, first)
            first = null
            onDisk { channel.force(true) }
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
            runCatching { storage.deletePart(item) }
            Outcome.Failed(Problem.CHANGED, item.copy(segments = "[]", done = 0, size = -1, validator = null, partUri = null))
        } catch (e: DownloadFiles.NoRoom) {
            Outcome.Failed(if (e.tooBig) Problem.TOO_BIG else Problem.DISK_FULL, kept(item))
        } catch (e: OnDisk) {
            Outcome.Failed(Problem.STORAGE, kept(item))
        } catch (e: HttpProblem) {
            Outcome.Failed(Problem.ofStatus(e.status), kept(item))
        } catch (e: WebPage) {
            Outcome.Failed(Problem.WEB_PAGE, kept(item))
        } catch (e: IOException) {
            // Its requests ended because it was stopped: no failure.
            ensureActive()
            Outcome.Failed(Problem.NETWORK, kept(item))
        } catch (e: IllegalArgumentException) {
            // An address no request can be made of.
            Outcome.Failed(Problem.SERVER, item)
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

    /** [item] with the parts as far as they came: a failure's row says what is really on the phone. */
    private fun kept(item: DownloadEntity): DownloadEntity {
        if (!this::parts.isInitialized || !item.resumable) return item
        val snapshot = synchronized(lock) { parts.toList() }
        return item.copy(segments = Segments.encode(snapshot), done = Segments.done(snapshot))
    }

    /** The request for bytes [from]..[upTo] (-1: to the end; at most [rangeMax] of them), resumed only while [validator] holds. */
    private fun open(item: DownloadEntity, from: Long, upTo: Long, validator: String?): Response {
        val to = if (rangeMax <= 0) upTo else (from + rangeMax - 1).let { if (upTo >= 0) minOf(upTo, it) else it }
        val req = Request.Builder().url(item.finalUrl ?: item.url)
            .header("User-Agent", item.userAgent ?: userAgent)
            // The bytes as they are on the server: their count is what the parts count.
            .header("Accept-Encoding", "identity")
            .header("Range", if (to >= 0) "bytes=$from-$to" else "bytes=$from-")
            .apply {
                // Asked for where it was sent on to last time: what that other address may know.
                val there = item.finalUrl ?: item.url
                Referers.onward(item.referer, item.url, there)?.let { header("Referer", it) }
                item.cookies?.takeIf { it.isNotBlank() && SiteCookies.goWith(item.url, there) }?.let { header("Cookie", it) }
                validator?.let { header("If-Range", it) }
                headers.forEach { (k, v) -> header(k, v) }
            }.build()
        val res = calls.answer(http.newCall(req))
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
        val serverName = res.header("Content-Disposition")?.let(Naming::dispositionName).takeUnless { item.ownName }
        // A web page where a file was asked for (a video's page, a sign-in, an expired link's
        // notice) isn't saved as an .html file: the download stops and says so. A page the address
        // names (…/page.html) or one the server sends as an attachment is a file like any other.
        if (isPage(res) && !isPageName(Naming.fileName(null, item.url))) throw WebPage()
        if (keepName) return item.copy(finalUrl = finalUrl, size = size, resumable = ranged && size > 0, validator = validator, mime = mime?.substringBefore(';')?.trim())
        val base = if (serverName != null) Naming.sanitize(serverName.split('/', '\\').last()) else
            item.fileName.takeIf { it.isNotBlank() && it != "download" } ?: Naming.fileName(null, finalUrl)
        val wanted = Types.typed(base, mime)
        val name = if (wanted == item.fileName) wanted else storage.uniqueName(dir, wanted, inUse(item.dir) - item.fileName.lowercase())
        return item.copy(
            finalUrl = finalUrl, size = size, resumable = ranged && size > 0, validator = validator,
            mime = mime?.substringBefore(';')?.trim(), fileName = name,
        )
    }

    /** Whether [res] is a web page shown to a person, not one sent as a file. */
    private fun isPage(res: Response): Boolean =
        isPage(res.header("Content-Type")) && res.header("Content-Disposition")?.let(Naming::dispositionName) == null

    private fun isPage(mime: String?): Boolean =
        mime?.substringBefore(';')?.trim()?.lowercase().let { it == "text/html" || it == "application/xhtml+xml" }

    private fun isPageName(name: String) = name.lowercase().let { it.endsWith(".html") || it.endsWith(".htm") }

    /**
     * The answer [res] to the bytes of [item] asked from [from], looked at before any of them is
     * written: a page in their place (a Wi-Fi's sign-in) leaves what was downloaded alone and is
     * asked again later; another file now behind the address ([Changed]) starts over; bytes from
     * another place than asked are not written at all.
     */
    private fun checked(item: DownloadEntity, res: Response, from: Long): Response {
        fun refuse(e: IOException): Nothing {
            res.close()
            throw e
        }
        if (isPage(res) && !isPage(item.mime) && !isPageName(item.fileName)) refuse(WebPage())
        val v = item.validator
        val now = if (v != null && v.endsWith("GMT")) res.header("Last-Modified") else res.header("ETag")?.takeUnless { it.startsWith("W/") }
        if (v != null && now != null && now != v) refuse(Changed())
        if (res.code != 206) {
            // Asked for a part, given the whole file: it is another file now.
            val length = res.body.contentLength()
            if (from > 0 || (item.size > 0 && length >= 0 && length != item.size)) refuse(Changed())
            return res
        }
        val range = ContentRange.of(res.header("Content-Range"))
        if (range != null) {
            if (item.size > 0 && range.total >= 0 && range.total != item.size) refuse(Changed())
            if (range.from != from) refuse(IOException("asked from $from, given from ${range.from}"))
        }
        return res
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
                val pieces = synchronized(lock) { parts.toList() }
                report(Live(bytes, item.size, speed.toLong(), pieces.count { !it.complete }.coerceAtLeast(1), parts = pieces))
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
                val moved = moves()
                try {
                    if (res == null) while (!allowed()) delay(200)
                    val r = res ?: checked(item, open(item, p.next, p.end, item.validator), p.next)
                    res = null
                    r.use { read(it, channel, index) }
                    // It ended properly and brought nothing: not asked again without a wait.
                    if (item.size > 0 && synchronized(lock) { parts[index].next } == p.next) throw IOException("an answer without bytes")
                    failures = 0
                } catch (e: CancellationException) {
                    res?.close()
                    throw e
                } catch (e: Changed) {
                    throw e
                } catch (e: OnDisk) {
                    throw e
                } catch (e: DownloadFiles.NoRoom) {
                    throw e
                } catch (e: WebPage) {
                    throw e
                } catch (e: HttpProblem) {
                    if (e.status in 400..499 && e.status != 408 && e.status != 429) throw e
                    failures = retryOrThrow(item, failures, e)
                } catch (e: IOException) {
                    res = null
                    failures = when {
                        // The phone is on another network: asked again over it straight away.
                        item.resumable && moves() != moved -> 0
                        // Bytes came before it dropped: the tries are for a line that brings nothing.
                        synchronized(lock) { parts[index].next } > p.next -> retryOrThrow(item, 0, e)
                        else -> retryOrThrow(item, failures, e)
                    }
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
        delay(backoff(failures + 1))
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
            onDisk { while (bb.hasRemaining()) written += channel.write(bb, at + written) }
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
