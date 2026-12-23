package ke.co.kavangi.dannex.video

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/**
 * A large file on a server read as if it were here, in blocks fetched when they are first needed
 * and kept: to take a part out of a long video, only its header and the bytes of that part are
 * ever asked for. The next few blocks are fetched ahead.
 */
class Blocks(
    override val length: Long,
    private val dir: File,
    private val scope: CoroutineScope,
    /** Fetches bytes [from]..[to] into a file, whole or not at all. */
    private val fetch: suspend (from: Long, to: Long, File) -> Unit,
    private val block: Long = BLOCK,
    private val ahead: Int = 3,
) : Reel {
    val bytes = AtomicLong(dir.listFiles()?.filter { it.name.endsWith(END) }?.sumOf { it.length() } ?: 0)
    private val asked = ConcurrentHashMap<Long, CompletableDeferred<Unit>>()
    private val atOnce = Semaphore(ahead + 1)

    private fun file(i: Long) = File(dir, "%07d$END".format(java.util.Locale.ROOT, i))

    private fun want(i: Long): CompletableDeferred<Unit>? {
        if (i < 0 || i * block >= length || file(i).exists()) return null
        var mine = false
        val d = asked.getOrPut(i) {
            mine = true
            CompletableDeferred()
        }
        if (mine) {
            scope.launch(Dispatchers.IO) {
                try {
                    atOnce.withPermit { if (!file(i).exists()) fetch(i * block, minOf((i + 1) * block, length) - 1, file(i)) }
                    bytes.addAndGet(file(i).length())
                    d.complete(Unit)
                } catch (e: Throwable) {
                    asked.remove(i)
                    d.completeExceptionally(e)
                    if (e is CancellationException) throw e
                }
            }.invokeOnCompletion { e -> if (e != null) d.completeExceptionally(e) } // Stopped before it began.
        }
        return d
    }

    /** Waits for block [i] on this thread (the reader's, one made for waiting). */
    private fun here(i: Long): File {
        val d = want(i)
        for (k in 1..ahead) want(i + k)
        if (d != null) {
            runBlocking {
                try {
                    d.await()
                } catch (e: CancellationException) {
                    throw IOException("stopped", e)
                }
            }
        }
        return file(i)
    }

    override fun open(at: Long): InputStream = object : InputStream() {
        private var pos = at
        private var index = -1L
        private var file: RandomAccessFile? = null

        override fun read(): Int {
            val b = ByteArray(1)
            return if (read(b, 0, 1) < 0) -1 else b[0].toInt() and 0xff
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (pos >= length) return -1
            if (len == 0) return 0
            val i = pos / block
            if (i != index) {
                file?.close()
                file = null
                file = RandomAccessFile(here(i), "r").also { it.seek(pos - i * block) }
                index = i
            }
            val n = file!!.read(b, off, len)
            if (n <= 0) throw IOException("a block ended early")
            pos += n
            return n
        }

        override fun close() {
            file?.close()
            file = null
        }
    }

    companion object {
        const val BLOCK = 1024L * 1024
        private const val END = ".block"
    }
}
