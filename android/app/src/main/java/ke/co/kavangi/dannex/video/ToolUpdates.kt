package ke.co.kavangi.dannex.video

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

/**
 * What reads the pages kept new by itself: sites change, and the reader that knows them with
 * them. As on the desktop (`crates/tools/src/update`): the newest release's list of files is
 * taken only with its maker's signature, the file only when it is the one listed, and it is used
 * only once it has run on this phone; until then, and whenever anything is off, the one the app
 * came with stays.
 */
class ToolUpdates(
    private val tools: Tools,
    private val http: OkHttpClient,
    /** The maker's public key. */
    private val key: () -> ByteArray,
    private val releases: String = RELEASES,
    private val waits: List<Long> = listOf(3_000, 10_000, 30_000),
) {
    private val lock = Mutex()

    /** Looks for a newer reader and puts it in place; its version, or null when there is none or it can't be had. */
    suspend fun look(): String? = withContext(Dispatchers.IO) {
        if (tools.able != Tools.Able.YES || !lock.tryLock()) return@withContext null
        try {
            newest()
        } catch (e: CancellationException) {
            throw e
        } catch (_: IOException) {
            null
        } catch (_: LookFailed) {
            null
        } finally {
            lock.unlock()
        }
    }

    private suspend fun newest(): String? {
        val quick = http.newBuilder().callTimeout(60, TimeUnit.SECONDS).build()
        // The newest release's page has its number in its address.
        val tag = again { quick.newCall(Request.Builder().url("$releases/latest").head().build()).execute().use { tagOf(it) } } ?: return null
        if (!Tools.newer(tag, tools.version)) return null
        val sums = again { bytes(quick, "$releases/download/$tag/$SUMS", 256 * 1024) }
        val signature = again { bytes(quick, "$releases/download/$tag/$SUMS.sig", 64 * 1024) }
        if (!OpenPgp.signed(sums, signature, key())) return null
        val sum = sumOf(String(sums, Charsets.UTF_8)) ?: return null
        tools.home.cache.mkdirs()
        val file = File(tools.home.cache, "reader-$tag.new")
        try {
            again { fetch("$releases/download/$tag/$FILE", file) }
            if (sha256(file) != sum) return null
            tools.unpack(listOf({ file.inputStream() }), tools.readerDir(tag))
        } finally {
            file.delete()
        }
        // It has to start here, and be what it says, before it takes the place of one that works.
        val ran = tools.run(Asks.version, limitMs = 60_000, most = 4_096, reader = tag)
        if (!ran.ok || String(ran.out, Charsets.UTF_8).trim() != tag) {
            tools.remove(tools.readerDir(tag))
            return null
        }
        tools.use(tag)
        return tag
    }

    private fun tagOf(res: Response): String? {
        if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
        val path = res.request.url.encodedPath.trimEnd('/')
        return path.substringAfterLast("/releases/tag/", "").takeIf { VERSION.matches(it) }
    }

    private fun bytes(client: OkHttpClient, url: String, max: Int): ByteArray = client.newCall(Request.Builder().url(url).build()).execute().use { res ->
        if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
        Pieces.readAtMost(res, max)
    }

    private suspend fun fetch(url: String, to: File) {
        val client = http.newBuilder().readTimeout(90, TimeUnit.SECONDS).callTimeout(15, TimeUnit.MINUTES).build()
        client.newCall(Request.Builder().url(url).build()).execute().use { res ->
            if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
            to.outputStream().use { out ->
                val source = res.body.byteStream()
                val buf = ByteArray(64 * 1024)
                var n = 0L
                while (true) {
                    kotlin.coroutines.coroutineContext.ensureActive()
                    val k = source.read(buf)
                    if (k < 0) break
                    n += k
                    if (n > MOST) throw IOException("larger than it may be")
                    out.write(buf, 0, k)
                }
            }
        }
    }

    /** Tried again after a network's hiccup, a few times. */
    private suspend fun <T> again(block: suspend () -> T): T {
        for (w in waits) {
            try {
                return block()
            } catch (_: IOException) {
                delay(w)
            }
        }
        return block()
    }

    companion object {
        private const val RELEASES = "https://github.com/yt-dlp/yt-dlp/releases"
        private const val SUMS = "SHA2-256SUMS"
        private const val FILE = "yt-dlp"
        private const val MOST = 24L * 1024 * 1024
        private val VERSION = Regex("\\d{4}\\.\\d{1,2}\\.\\d{1,2}(\\.\\d{1,8})?")

        /** The SHA-256 a release's list gives for the reader's file. */
        internal fun sumOf(list: String): String? = list.lineSequence().map { it.trim().split(Regex("\\s+"), 2) }
            .firstOrNull { it.size == 2 && it[1].removePrefix("*") == FILE }?.get(0)?.lowercase()?.takeIf { s -> s.length == 64 && s.all { it in "0123456789abcdef" } }

        internal fun sha256(f: File): String {
            val d = MessageDigest.getInstance("SHA-256")
            f.inputStream().use { s ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = s.read(buf)
                    if (n < 0) break
                    d.update(buf, 0, n)
                }
            }
            return d.digest().joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }
        }
    }
}
