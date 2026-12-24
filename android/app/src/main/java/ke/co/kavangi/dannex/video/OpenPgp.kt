package ke.co.kavangi.dannex.video

import java.math.BigInteger
import java.security.KeyFactory
import java.security.MessageDigest
import java.security.Signature
import java.security.spec.RSAPublicKeySpec

/**
 * As much of OpenPGP (RFC 9580) as it takes to check that a list was signed with a key the app
 * carries, as the desktop checks it (`crates/tools/src/openpgp.rs`): version 4 signatures of a
 * file, SHA-256 or SHA-512, RSA. Anything else is no signature; every length is looked at before
 * it is believed.
 */
object OpenPgp {
    private class Packet(val tag: Int, val body: ByteArray)

    private class Key(val id: ByteArray, val n: BigInteger, val e: BigInteger)

    /** Whether [signature] (armoured or not) of [data] was made with a key in [keys]. */
    fun signed(data: ByteArray, signature: ByteArray, keys: ByteArray): Boolean = runCatching {
        val known = packets(plain(keys)).filter { it.tag == 6 || it.tag == 14 }.mapNotNull { key(it.body) }
        packets(plain(signature)).filter { it.tag == 2 }.any { s -> known.any { k -> check(data, s.body, k) } }
    }.getOrDefault(false)

    private fun check(data: ByteArray, s: ByteArray, key: Key): Boolean {
        if (s.size < 10 || u(s, 0) != 4 || u(s, 1) != 0 || u(s, 2) != 1) return false
        val hash = when (u(s, 3)) {
            8 -> "SHA256"
            10 -> "SHA512"
            else -> return false
        }
        val hashed = u16(s, 4)
        val headEnd = 6 + hashed
        if (headEnd + 2 > s.size) return false
        val loose = u16(s, headEnd)
        var at = headEnd + 2 + loose
        if (at + 2 > s.size) return false
        // Made by another key: not tried (the right one's answer is what counts).
        val issuer = issuer(s, 6, headEnd) ?: issuer(s, headEnd + 2, at)
        if (issuer != null && !issuer.contentEquals(key.id)) return false
        val trailer = byteArrayOf(4, 0xff.toByte(), (headEnd ushr 24).toByte(), (headEnd ushr 16).toByte(), (headEnd ushr 8).toByte(), headEnd.toByte())
        val digest = MessageDigest.getInstance(if (hash == "SHA256") "SHA-256" else "SHA-512").run {
            update(data)
            update(s, 0, headEnd)
            update(trailer)
            digest()
        }
        if (digest[0] != s[at] || digest[1] != s[at + 1]) return false
        at += 2
        val value = mpi(s, at)?.first ?: return false
        val size = (key.n.bitLength() + 7) / 8
        val raw = value.toByteArray().dropWhile { it == 0.toByte() }.toByteArray()
        if (raw.size > size || key.n.bitLength() < 2048) return false
        return Signature.getInstance("${hash}withRSA").run {
            initVerify(KeyFactory.getInstance("RSA").generatePublic(RSAPublicKeySpec(key.n, key.e)))
            update(data)
            update(s, 0, headEnd)
            update(trailer)
            verify(ByteArray(size - raw.size) + raw)
        }
    }

    /** The id of the key a signature says made it, in subpackets [from] until [to]. */
    private fun issuer(s: ByteArray, from: Int, to: Int): ByteArray? {
        var at = from
        while (at < to) {
            val first = u(s, at)
            val (length, head) = when {
                first < 192 -> first to 1
                first < 255 -> {
                    if (at + 2 > to) return null
                    ((first - 192) shl 8) + u(s, at + 1) + 192 to 2
                }
                else -> return null
            }
            if (length < 1 || at + head + length > to) return null
            if (u(s, at + head) and 0x7f == 16 && length == 9) return s.copyOfRange(at + head + 1, at + head + 9)
            at += head + length
        }
        return null
    }

    private fun key(b: ByteArray): Key? {
        if (b.size < 10 || u(b, 0) != 4 || u(b, 5) !in 1..3) return null
        val (n, next) = mpi(b, 6) ?: return null
        val (e, _) = mpi(b, next) ?: return null
        val id = MessageDigest.getInstance("SHA-1").run {
            update(byteArrayOf(0x99.toByte(), (b.size ushr 8).toByte(), b.size.toByte()))
            digest(b)
        }
        return Key(id.copyOfRange(12, 20), n, e)
    }

    private fun mpi(b: ByteArray, at: Int): Pair<BigInteger, Int>? {
        if (at + 2 > b.size) return null
        val bytes = (u16(b, at) + 7) / 8
        if (bytes == 0 || at + 2 + bytes > b.size) return null
        return BigInteger(1, b.copyOfRange(at + 2, at + 2 + bytes)) to at + 2 + bytes
    }

    private fun packets(b: ByteArray): List<Packet> {
        val out = mutableListOf<Packet>()
        var at = 0
        while (at < b.size) {
            val h = u(b, at++)
            if (h and 0x80 == 0) break
            val tag: Int
            val length: Int
            if (h and 0x40 != 0) {
                tag = h and 0x3f
                val l = u(b, at++)
                length = when {
                    l < 192 -> l
                    l < 224 -> ((l - 192) shl 8) + u(b, at++) + 192
                    l == 255 -> int(b, at).also { at += 4 }
                    else -> return out
                }
            } else {
                tag = h shr 2 and 0x0f
                length = when (h and 3) {
                    0 -> u(b, at++)
                    1 -> u16(b, at).also { at += 2 }
                    2 -> int(b, at).also { at += 4 }
                    else -> return out
                }
            }
            if (length < 0 || at > b.size || length > b.size - at) break
            out += Packet(tag, b.copyOfRange(at, at + length))
            at += length
        }
        return out
    }

    /** [b] without its armour (`-----BEGIN PGP …`), when it has one. */
    private fun plain(b: ByteArray): ByteArray {
        val text = String(b, Charsets.ISO_8859_1)
        if (!text.trimStart().startsWith("-----BEGIN PGP")) return b
        val lines = text.lines().map { it.trim() }
        val from = lines.indexOfFirst { it.startsWith("-----BEGIN PGP") }
        val to = lines.withIndex().first { (i, l) -> i > from && l.startsWith("-----END PGP") }.index
        val body = lines.subList(from + 1, to).let { all -> all.drop(all.indexOfFirst { it.isEmpty() } + 1) }.filter { it.isNotEmpty() && !it.startsWith("=") }
        return base64(body.joinToString(""))
    }

    /** Android 6 and 7 have no java.util.Base64: these few lines have no need of the phone's own either. */
    private fun base64(s: String): ByteArray {
        val abc = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        val out = java.io.ByteArrayOutputStream(s.length * 3 / 4)
        var bits = 0
        var held = 0
        for (c in s) {
            if (c == '=') break
            val v = abc.indexOf(c)
            require(v >= 0) { "not base64" }
            bits = bits shl 6 or v
            held += 6
            if (held >= 8) {
                held -= 8
                out.write(bits ushr held and 0xff)
            }
        }
        return out.toByteArray()
    }

    private fun u(b: ByteArray, at: Int) = b[at].toInt() and 0xff
    private fun u16(b: ByteArray, at: Int) = (u(b, at) shl 8) or u(b, at + 1)
    private fun int(b: ByteArray, at: Int) = (u16(b, at) shl 16) or u16(b, at + 2)
}
