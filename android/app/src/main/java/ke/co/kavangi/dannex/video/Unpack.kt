package ke.co.kavangi.dannex.video

import java.io.BufferedInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.zip.ZipInputStream

/** A zip's files written into a folder, nowhere else, and no more than was said. */
object Unpack {
    /** [from] (closed after) into [to] (made when it isn't there); [step] hears the bytes read so far, [alive] says whether to go on. */
    fun zip(from: InputStream, to: File, most: Long, step: (Long) -> Unit = {}, alive: () -> Boolean = { true }) {
        val counted = Counted(BufferedInputStream(from, 128 * 1024))
        counted.use { unzip(it, to, most, step, alive) }
    }

    private fun unzip(counted: Counted, to: File, most: Long, step: (Long) -> Unit, alive: () -> Boolean) {
        val root = to.canonicalFile
        if (!root.isDirectory && !root.mkdirs()) throw IOException("no folder for the files")
        var written = 0L
        var files = 0
        ZipInputStream(afterScript(counted)).use { zip ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val e = zip.nextEntry ?: break
                if (!alive()) throw IOException("stopped")
                val f = File(root, e.name).canonicalFile
                if (f != root && !f.path.startsWith(root.path + File.separator)) throw IOException("a file that would land elsewhere")
                if (e.isDirectory) {
                    f.mkdirs()
                    continue
                }
                f.parentFile?.mkdirs()
                f.outputStream().use { out ->
                    while (true) {
                        val n = zip.read(buf)
                        if (n < 0) break
                        written += n
                        if (written > most) throw IOException("more than it may hold")
                        out.write(buf, 0, n)
                    }
                }
                // What is run or read as code is never written to again.
                f.setReadOnly()
                files++
                step(counted.count)
            }
        }
        if (files == 0) throw IOException("nothing in it")
    }

    /** A zip made to be run begins with a line naming its program: the zip is what comes after. */
    private fun afterScript(s: InputStream): InputStream {
        s.mark(512)
        val head = ByteArray(256)
        var n = 0
        while (n < head.size) {
            val r = s.read(head, n, head.size - n)
            if (r < 0) break
            n += r
        }
        s.reset()
        for (i in 0 until n - 3) {
            if (head[i] == 'P'.code.toByte() && head[i + 1] == 'K'.code.toByte() && head[i + 2].toInt() == 3 && head[i + 3].toInt() == 4) {
                var left = i.toLong()
                while (left > 0) left -= s.skip(left).also { if (it <= 0) throw IOException("cut short") }
                return s
            }
        }
        throw IOException("not a zip")
    }

    private class Counted(private val s: InputStream) : InputStream() {
        var count = 0L
        private var marked = 0L
        override fun read(): Int = s.read().also { if (it >= 0) count++ }
        override fun read(b: ByteArray, off: Int, len: Int): Int = s.read(b, off, len).also { if (it > 0) count += it }
        override fun skip(n: Long): Long = s.skip(n).also { count += it }
        override fun available() = s.available()
        override fun close() = s.close()
        override fun markSupported() = true
        override fun mark(readlimit: Int) {
            s.mark(readlimit)
            marked = count
        }

        override fun reset() {
            s.reset()
            count = marked
        }
    }
}
