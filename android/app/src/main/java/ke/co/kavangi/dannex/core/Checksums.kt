package ke.co.kavangi.dannex.core

import java.io.InputStream
import java.security.MessageDigest

/** A file's checksums, as sites print them beside a download to compare with. */
data class Checksums(val sha256: String, val sha1: String, val md5: String) {

    /** Which of them [text] is (pasted from a site: letter case, spaces and a `sha256:` before it aside), or null. */
    fun matches(text: String): String? {
        val t = clean(text)
        return when (t) {
            sha256 -> "SHA-256"
            sha1 -> "SHA-1"
            md5 -> "MD5"
            else -> null
        }
    }

    companion object {
        /** All three of [input]'s bytes in one reading; [read] is told how many were read so far. */
        fun of(input: InputStream, read: (Long) -> Unit = {}): Checksums {
            val all = listOf("SHA-256", "SHA-1", "MD5").map(MessageDigest::getInstance)
            val buf = ByteArray(1 shl 17)
            var total = 0L
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                all.forEach { it.update(buf, 0, n) }
                total += n
                read(total)
            }
            val (a, b, c) = all.map { d -> d.digest().joinToString("") { "%02x".format(it) } }
            return Checksums(a, b, c)
        }

        /** [text] as a checksum is compared: its hexadecimal digits, lowercase, without a name before it. */
        fun clean(text: String): String = text.substringAfterLast(':').filterNot { it.isWhitespace() || it == '-' }.lowercase()

        /** Whether [text] can be a checksum of the kinds known (32, 40 or 64 hexadecimal digits). */
        fun looksRight(text: String): Boolean = clean(text).let { t -> t.length in setOf(32, 40, 64) && t.all { it in '0'..'9' || it in 'a'..'f' } }
    }
}
