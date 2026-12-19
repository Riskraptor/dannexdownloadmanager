package ke.co.kavangi.dannex.naming

import java.net.URI
import java.net.URLDecoder
import java.nio.charset.StandardCharsets

/**
 * Choosing a download's file name, as the desktop does (`crates/engine/src/naming.rs`): the
 * server's name (`Content-Disposition`), else the address's last part, made a safe single file
 * name on every system the file may travel to (Windows being the strictest).
 */
object Naming {

    /** Longest file name made, in UTF-16 units (NTFS allows 255; the part file adds its own). */
    const val MAX_NAME = 230

    /**
     * Longest file name made, in bytes: Android's file systems take 255 of them, and a letter
     * outside the Latin alphabet is two or three (230 Arabic letters are 460). The part file's
     * ending (`.ddm.part`) and a number (` (999)`) fit beside it.
     */
    const val MAX_BYTES = 255 - 9 - 6

    /**
     * The file name for a download: from [contentDisposition] when it names one, else the last
     * segment of [url]'s path, percent-decoded; only its last path component; [sanitize]d.
     */
    fun fileName(contentDisposition: String?, url: String): String {
        val fromUrl = runCatching {
            val path = URI(url.trim()).rawPath ?: ""
            percentDecode(path.substringAfterLast('/'))
        }.getOrNull()
        val name = contentDisposition?.let(::dispositionName) ?: fromUrl ?: ""
        // A header may carry a path; only its last component is kept.
        val last = name.split('/', '\\').lastOrNull() ?: ""
        return sanitize(last)
    }

    /**
     * The file name a `Content-Disposition` value suggests (RFC 6266), read as browsers do:
     * `filename*` (RFC 8187, UTF-8 or ISO-8859-1) wins over `filename`; a plain `filename` is
     * unquoted and percent-encoded UTF-8 in it decoded. Not sanitized.
     */
    fun dispositionName(value: String): String? {
        val params = dispositionParams(value)
        fun param(key: String) = params.firstOrNull { it.first.equals(key, ignoreCase = true) }?.second
        val extended = param("filename*")?.let(::decodeExtended)?.takeIf { it.isNotBlank() }
        return extended ?: param("filename")?.let(::decodePlain)?.takeIf { it.isNotBlank() }
    }

    /** The parameters after the disposition type, values unquoted (a quoted one may hold `;`). */
    private fun dispositionParams(value: String): List<Pair<String, String>> {
        val semi = value.indexOf(';')
        val rest = when {
            semi >= 0 && value.substring(0, semi).contains('=') -> value
            semi >= 0 -> value.substring(semi + 1)
            value.contains('=') -> value
            else -> ""
        }
        val out = mutableListOf<Pair<String, String>>()
        var i = 0
        while (i < rest.length) {
            val name = StringBuilder()
            while (i < rest.length) {
                val c = rest[i++]
                when (c) {
                    '=' -> break
                    ';' -> name.setLength(0)
                    else -> name.append(c)
                }
            }
            while (i < rest.length && rest[i].isWhitespace()) i++
            val v = StringBuilder()
            val quoted = i < rest.length && rest[i] == '"'
            if (quoted) {
                i++
                while (i < rest.length) {
                    val c = rest[i++]
                    if (c == '\\') {
                        if (i < rest.length) v.append(rest[i++])
                    } else if (c == '"') {
                        break
                    } else {
                        v.append(c)
                    }
                }
                // Anything after the closing quote, up to the next parameter, is not part of it.
                while (i < rest.length && rest[i++] != ';') continue
            } else {
                while (i < rest.length) {
                    val c = rest[i++]
                    if (c == ';') break
                    v.append(c)
                }
            }
            val key = name.toString().trim()
            if (key.isNotEmpty()) out += key to if (quoted) v.toString() else v.toString().trimEnd()
        }
        return out
    }

    /** `UTF-8''na%C3%AFve.txt` → `naïve.txt`; other charsets, or bad UTF-8, refused. */
    private fun decodeExtended(v: String): String? {
        val parts = v.split('\'', limit = 3)
        if (parts.size < 3) return null
        val bytes = percentBytes(parts[2].trim())
        return when (parts[0].trim().lowercase()) {
            "utf-8", "utf8" -> strictUtf8(bytes)
            "iso-8859-1", "iso_8859-1", "latin1", "us-ascii" -> String(bytes, StandardCharsets.ISO_8859_1)
            else -> null
        }
    }

    /** A plain name, or its percent-encoded UTF-8 decoded when that gives non-ASCII text. */
    private fun decodePlain(v: String): String {
        if (v.contains('%')) {
            val decoded = strictUtf8(percentBytes(v))
            if (decoded != null && decoded.any { it.code > 127 }) return decoded
        }
        return v
    }

    private fun percentBytes(s: String): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val raw = s.toByteArray(StandardCharsets.UTF_8)
        var i = 0
        while (i < raw.size) {
            val b = raw[i]
            if (b == '%'.code.toByte() && i + 2 < raw.size) {
                val hi = Character.digit(raw[i + 1].toInt().toChar(), 16)
                val lo = Character.digit(raw[i + 2].toInt().toChar(), 16)
                if (hi >= 0 && lo >= 0) {
                    out.write(hi * 16 + lo)
                    i += 3
                    continue
                }
            }
            out.write(b.toInt())
            i++
        }
        return out.toByteArray()
    }

    private fun strictUtf8(bytes: ByteArray): String? = runCatching {
        StandardCharsets.UTF_8.newDecoder()
            .decode(java.nio.ByteBuffer.wrap(bytes))
            .toString()
    }.getOrNull()

    /** Percent-decoding of an address's path segment, invalid UTF-8 replaced (as `decode_utf8_lossy`). */
    fun percentDecode(segment: String): String =
        String(percentBytes(segment), StandardCharsets.UTF_8)

    /**
     * [name] as a valid single file name on Windows: invisible format characters dropped (a
     * right-to-left override shows `invoice‮fdp.exe` as "invoiceexe.pdf"), controls and
     * `<>:"/\|?*` made `_`, trailing dots and spaces off, at most [MAX_NAME] long (extension
     * kept), `download` when nothing is left, and Windows' device names (`CON`…) prefixed.
     */
    fun sanitize(name: String): String {
        val cleaned = buildString {
            var i = 0
            while (i < name.length) {
                val cp = name.codePointAt(i)
                i += Character.charCount(cp)
                if (isFormatChar(cp)) continue
                // Half a letter (a cut name's end) isn't text, and no file system takes it as it is.
                if (cp in 0xD800..0xDFFF || Character.isISOControl(cp) || "<>:\"/\\|?*".indexOf(cp.toChar()) >= 0 && cp < 128) {
                    append('_')
                } else {
                    appendCodePoint(cp)
                }
            }
        }
        val c = clamp(cleaned.trim().trimEnd('.', ' '), MAX_NAME)
        if (c.isEmpty()) return "download"
        return if (isWindowsReserved(c)) "_$c" else c
    }

    /** Whether [name] (with or without an extension) is one of Windows' reserved device names. */
    fun isWindowsReserved(name: String): Boolean {
        val stem = name.split('.').first().trim().uppercase()
        if (stem in setOf("CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$")) return true
        if ((stem.startsWith("COM") || stem.startsWith("LPT")) && stem.codePointCount(0, stem.length) == 4) {
            val last = stem.codePointAt(stem.offsetByCodePoints(0, 3))
            return last in '0'.code..'9'.code || last == '¹'.code || last == '²'.code || last == '³'.code
        }
        return false
    }

    /** Unicode's format characters (category Cf): bidi marks and overrides, zero-width ones, tags. */
    fun isFormatChar(cp: Int): Boolean = when (cp) {
        0xAD, 0x61C, 0x6DD, 0x70F, 0x8E2, 0x180E, 0xFEFF, 0x110BD, 0x110CD, 0xE0001 -> true
        in 0x600..0x605, in 0x890..0x891, in 0x200B..0x200F, in 0x202A..0x202E,
        in 0x2060..0x2064, in 0x2066..0x206F, in 0xFFF9..0xFFFB, in 0x13430..0x1343F,
        in 0x1BCA0..0x1BCA3, in 0x1D173..0x1D17A, in 0xE0020..0xE007F -> true
        else -> false
    }

    /** [name] shortened to [max] UTF-16 units and [bytes] bytes, keeping a short extension; no trailing dot or space. */
    fun clamp(name: String, max: Int, bytes: Int = MAX_BYTES): String {
        val n = name.trimEnd('.', ' ')
        if (n.length <= max && utf8(n) <= bytes) return n
        val dot = n.lastIndexOf('.')
        val ext = if (dot > 0 && n.length - dot in 2..16 && !n.substring(dot + 1).contains(' ')) n.substring(dot) else ""
        val stem = if (ext.isEmpty()) n else n.substring(0, dot)
        val trimmed = start(stem, max - ext.length, bytes - utf8(ext)).trimEnd('.', ' ')
        if (trimmed.isEmpty()) return start(n, max, bytes).trimEnd('.', ' ')
        return "$trimmed$ext".trimEnd('.', ' ')
    }

    /** As much of the start of [s] as fits [max] UTF-16 units and [bytes] bytes, letters whole. */
    private fun start(s: String, max: Int, bytes: Int): String {
        var i = 0
        var used = 0
        while (i < s.length) {
            val cp = s.codePointAt(i)
            val w = Character.charCount(cp)
            used += utf8(cp)
            if (i + w > max || used > bytes) break
            i += w
        }
        return s.substring(0, i)
    }

    private fun utf8(cp: Int): Int = when {
        cp < 0x80 -> 1
        cp < 0x800 -> 2
        cp < 0x10000 -> 3
        else -> 4
    }

    private fun utf8(s: String): Int = s.toByteArray(StandardCharsets.UTF_8).size

    /**
     * The name for a download in a folder that already holds [taken] (lowercase names): [name]
     * itself, else `stem (1).ext`, `stem (2).ext`… as the desktop numbers duplicates.
     */
    fun unique(name: String, taken: (String) -> Boolean): String {
        if (!taken(name.lowercase())) return name
        val dot = name.lastIndexOf('.')
        val (stem, ext) = if (dot > 0) name.substring(0, dot) to name.substring(dot) else name to ""
        var n = 1
        while (true) {
            val candidate = "$stem ($n)$ext"
            if (!taken(candidate.lowercase())) return candidate
            n++
        }
    }

    /** `URLDecoder` for a query value (magnet `dn=`): `+` is a space there. */
    fun decodeQueryValue(v: String): String =
        runCatching { URLDecoder.decode(v, "UTF-8") }.getOrDefault(v)
}
