package ke.co.kavangi.dannex.core

import java.io.ByteArrayOutputStream
import java.io.InputStream

/** At most [max] bytes of this stream (one more than that tells it was larger). */
fun InputStream.readAtMost(max: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buf = ByteArray(16 * 1024)
    while (out.size() <= max) {
        val n = read(buf, 0, minOf(buf.size, max + 1 - out.size()))
        if (n < 0) break
        out.write(buf, 0, n)
    }
    return out.toByteArray()
}
