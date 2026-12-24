package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.downloads.Calls
import ke.co.kavangi.dannex.downloads.DownloadFiles
import ke.co.kavangi.dannex.downloads.SpeedLimiter
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import javax.crypto.Cipher
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/** The site no longer answers these addresses (they ran out, or it wants new ones): looked up again. */
class Refused(val status: Int) : IOException("HTTP $status")

/**
 * What a request for a stream goes out with. All of it was given for [home]: a stream's pieces are
 * often on another site, which gets neither the cookies nor a sign-in, and is told of the page no
 * more than a browser tells it.
 */
class Asking(val userAgent: String, val headers: Map<String, String>, val cookies: String?, referer: String?, private val home: String) {
    /** The page these are asked for from: as its own request said, else as told. */
    val referer: String? = headers.entries.firstOrNull { it.key.equals("Referer", true) }?.value ?: referer

    /** [headers] without those a request sets itself. */
    val clean: Map<String, String> get() = headers.filterKeys { it.lowercase() !in OWN }

    fun request(url: String, from: Long = -1, to: Long = -1): Request = Request.Builder().url(url).apply {
        val there = SiteCookies.goWith(home, url)
        header("User-Agent", userAgent)
        // Bytes as they are on the server; a list or a key is asked for the same way.
        header("Accept-Encoding", "identity")
        Referers.onward(referer, home, url)?.let { runCatching { header("Referer", it) } }
        for ((k, v) in clean) if (there || !k.equals("Authorization", true)) runCatching { header(k, v) }
        cookies?.takeIf { there && it.isNotBlank() }?.let { runCatching { header("Cookie", it) } }
        if (from >= 0) header("Range", if (to >= 0) "bytes=$from-$to" else "bytes=$from-")
    }.build()

    companion object {
        /** Set by the request itself, never copied from a page's. */
        private val OWN = setOf("accept-encoding", "range", "host", "connection", "content-length", "cookie", "referer", "if-range", "if-none-match", "if-modified-since")
    }
}

/**
 * A stream's pieces fetched into a folder, several at once, each whole before it counts: after a
 * stop, a crash or a reboot only the missing ones are asked for. Scrambled ones (AES-128, the key
 * given to everybody) are written readable. A piece the site doesn't have is left out when it is
 * one among many; addresses that ran out are said ([Refused]), for new ones to be looked up.
 */
class Pieces(
    private val http: OkHttpClient,
    private val limiter: SpeedLimiter,
    private val asking: Asking,
    private val dir: File,
    private val moves: () -> Int = { 0 },
    private val allowed: () -> Boolean = { true },
    private val backoff: (Int) -> Long = { Backoff.after(it).coerceAtMost(8_000) },
    /** Room for [bytes] more where the pieces go: else [DownloadFiles.NoRoom]. */
    private val room: (Long) -> Unit = {},
    /** What some sites put before a piece's media is cut off (never from the middle of a file). */
    private val cleaned: Boolean = true,
) {
    val bytes = AtomicLong()
    val count = AtomicInteger()
    val active = AtomicInteger()
    private val calls = Calls()
    private val keys = ConcurrentHashMap<String, ByteArray>()
    private val keyLock = Mutex()

    fun file(n: Long) = File(dir, "%07d".format(java.util.Locale.ROOT, n))
    fun startFile(i: Int) = File(dir, "start%03d".format(java.util.Locale.ROOT, i))
    private fun gone(n: Long) = File(dir, "%07d.gone".format(java.util.Locale.ROOT, n))

    fun has(n: Long) = file(n).exists()

    /** Nothing more is to come of piece [n]: it is here, or the site doesn't have it. */
    fun settled(n: Long) = has(n) || gone(n).exists()

    fun forget(n: Long) {
        file(n).delete()
        gone(n).delete()
    }

    /** Counts what is already here of [list] (by place, not by the stream's own numbers). */
    fun resume(list: PieceList) {
        val here = dir.list()?.toSet().orEmpty()
        dir.listFiles()?.filter { it.name.endsWith(".new") }?.forEach { it.delete() }
        var b = 0L
        var c = 0
        for (i in list.pieces.indices) {
            val f = file(i.toLong())
            if (f.name in here) {
                b += f.length()
                c++
            } else if (gone(i.toLong()).name in here) {
                c++
            }
        }
        bytes.set(b)
        count.set(c)
    }

    /** Fetch every piece of [list] that isn't here, from place [from] on. */
    suspend fun load(list: PieceList, from: Int = 0, atOnce: Int = 4): Unit = withContext(Dispatchers.IO) {
        dir.mkdirs()
        val needed = list.pieces.drop(from).mapNotNull { it.start.takeIf { s -> s >= 0 } }.toSet()
        calls.during { for (i in needed) if (!startFile(i).exists()) fetch(list.starts[i], startFile(i)) }
        val next = AtomicInteger(from)
        val missing = AtomicInteger()
        val inRow = AtomicInteger()
        calls.during {
            repeat(atOnce.coerceIn(1, 16)) {
                launch {
                    while (true) {
                        val i = next.getAndIncrement()
                        if (i >= list.pieces.size) return@launch
                        val n = i.toLong()
                        if (settled(n)) continue
                        active.incrementAndGet()
                        try {
                            fetch(list.pieces[i], file(n))
                            inRow.set(0)
                            bytes.addAndGet(file(n).length())
                            count.incrementAndGet()
                        } catch (e: Missing) {
                            // Not the first, not several in a row, not more than a few of them all.
                            if (i == 0 || inRow.incrementAndGet() > 2 || missing.incrementAndGet() > maxOf(1, list.pieces.size / 50)) throw Refused(e.status)
                            gone(n).createNewFile()
                            count.incrementAndGet()
                        } finally {
                            active.decrementAndGet()
                        }
                    }
                }
            }
        }
    }

    /** One piece by itself, into [to]. */
    suspend fun one(p: Piece, to: File): Unit = withContext(Dispatchers.IO) {
        try {
            calls.during { fetch(p, to) }
        } catch (e: Missing) {
            throw Refused(e.status)
        }
    }

    private class Missing(val status: Int) : IOException("HTTP $status")

    private suspend fun fetch(p: Piece, to: File) {
        var failures = 0
        while (true) {
            while (!allowed()) delay(200)
            val moved = moves()
            try {
                once(p, to)
                return
            } catch (e: CancellationException) {
                throw e
            } catch (e: Refused) {
                throw e
            } catch (e: Missing) {
                throw e
            } catch (e: DownloadFiles.NoRoom) {
                throw e
            } catch (e: IOException) {
                if (moves() != moved) continue
                if (++failures > TRIES) throw e
                delay(backoff(failures))
            }
        }
    }

    private suspend fun once(p: Piece, to: File) {
        val key = p.key?.let { key(it) }
        val tmp = File(to.path + ".new")
        calls.answer(http.newCall(asking.request(p.url, p.from, p.to))).use { res ->
            status(res)
            // Asked for a part and given the whole: only the part is taken.
            var skip = if (p.from > 0 && res.code != 206) p.from else 0
            var left = if (p.to >= 0) p.to - p.from + 1 else Long.MAX_VALUE
            val length = res.body.contentLength()
            room(if (length > 0) length else 2_000_000)
            val cipher = key?.let { k -> Cipher.getInstance("AES/CBC/PKCS5Padding").apply { init(Cipher.DECRYPT_MODE, SecretKeySpec(k, "AES"), IvParameterSpec(hex(p.iv ?: ""))) } }
            var got = 0L
            try {
                FileOutputStream(tmp).use { out ->
                    val clean = Content.Cleaner(out, cleaned)
                    val source = res.body.byteStream()
                    val buf = ByteArray(BUFFER)
                    while (left > 0) {
                        val n = source.read(buf)
                        if (n < 0) break
                        var at = 0
                        if (skip > 0) {
                            at = minOf(skip, n.toLong()).toInt()
                            skip -= at
                        }
                        val take = minOf((n - at).toLong(), left).toInt()
                        if (take <= 0) continue
                        limiter.take(take)
                        left -= take
                        got += take
                        if (cipher == null) clean.write(buf, at, take) else cipher.update(buf, at, take)?.let { clean.write(it, 0, it.size) }
                    }
                    if (cipher != null) {
                        val last = try {
                            cipher.doFinal()
                        } catch (_: java.security.GeneralSecurityException) {
                            throw IOException("a piece couldn't be read with its key")
                        }
                        last?.let { clean.write(it, 0, it.size) }
                    }
                    clean.end()
                }
            } catch (e: IOException) {
                tmp.delete()
                throw onDisk(e)
            }
            if (p.to >= 0 && left > 0 || (length > 0 && p.to < 0 && got < length)) {
                tmp.delete()
                throw IOException("a piece ended early")
            }
            if (!tmp.renameTo(to)) {
                to.delete()
                if (!tmp.renameTo(to)) throw IOException("the work folder takes no file")
            }
        }
    }

    private fun onDisk(e: IOException): IOException {
        val m = e.message.orEmpty()
        return if (m.contains("ENOSPC") || m.contains("No space left", true)) DownloadFiles.NoRoom(false, m) else e
    }

    private fun status(res: Response) {
        val type = res.header("Content-Type")?.substringBefore(';')?.trim()?.lowercase()
        when {
            res.code == 404 || res.code == 410 -> throw Missing(res.code)
            res.code == 401 || res.code == 403 -> throw Refused(res.code)
            !res.isSuccessful -> throw IOException("HTTP ${res.code}")
            // A page in a piece's place: a Wi-Fi's sign-in, or the site's notice.
            type == "text/html" || type == "application/xhtml+xml" -> throw IOException("a web page, not a piece")
        }
    }

    private suspend fun key(url: String): ByteArray = keys[url] ?: keyLock.withLock {
        keys[url] ?: run {
            val b = calls.answer(http.newCall(asking.request(url))).use { res ->
                if (res.code in 400..499 && res.code != 408 && res.code != 429) throw Refused(res.code)
                if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
                readAtMost(res, 4_096)
            }
            if (b.size != 16) throw IOException("the stream's key isn't one")
            keys[url] = b
            b
        }
    }

    companion object {
        const val TRIES = 6
        private const val BUFFER = 64 * 1024

        internal fun hex(s: String): ByteArray {
            val t = s.padStart(32, '0').takeLast(32)
            return ByteArray(16) { i -> t.substring(i * 2, i * 2 + 2).toInt(16).toByte() }
        }

        /** [res]'s body, [max] bytes at most: an endless answer is an error, never a full memory. */
        fun readAtMost(res: Response, max: Int): ByteArray {
            val out = ByteArrayOutputStream()
            val source = res.body.byteStream()
            val buf = ByteArray(8 * 1024)
            while (true) {
                val n = source.read(buf)
                if (n < 0) return out.toByteArray()
                if (out.size() + n > max) throw IOException("more than $max bytes")
                out.write(buf, 0, n)
            }
        }
    }
}
