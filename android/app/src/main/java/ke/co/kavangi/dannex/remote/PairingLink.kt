package ke.co.kavangi.dannex.remote

import java.net.URI
import java.util.Locale

/**
 * The pairing QR code's link, as DDM's Pair a device window draws it
 * (`crates/remote/src/lib.rs` `Remote::pairing_link`): `https://HOST:PORT/#pair=CODE&ca=SHA256`,
 * CODE 8 digits and SHA256 the lowercase hex SHA-256 of DDM's certificate authority. Older DDMs
 * give no `&ca=`: the person then compares the certificate's fingerprint with DDM's.
 */
data class PairingLink(val host: String, val port: Int, val code: String, val caSha256: String?, val node: String? = null) {

    val baseUrl: String get() = baseUrl(host, port)

    companion object {
        const val DEFAULT_PORT = 8463
        private val CODE = Regex("""^\d{8}$""")
        private val SHA256 = Regex("""^[0-9a-f]{64}$""")
        private val NODE = Regex("""^[0-9a-zA-Z]{32,128}$""")

        fun baseUrl(host: String, port: Int): String {
            val h = if (host.contains(':') && !host.startsWith('[')) "[$host]" else host
            return "https://$h:$port"
        }

        /** The link in [raw] (scanned, shared or pasted, maybe with words around it), or null. */
        fun parse(raw: String): PairingLink? {
            val start = raw.indexOf("https://", ignoreCase = true).takeIf { it >= 0 } ?: return null
            val link = raw.substring(start).takeWhile { !it.isWhitespace() }
            val uri = runCatching { URI(link) }.getOrNull() ?: return null
            val host = uri.host?.removePrefix("[")?.removeSuffix("]")?.takeIf { it.isNotEmpty() } ?: return null
            val port = if (uri.port > 0) uri.port else 443
            val params = (uri.rawFragment ?: return null).split('&').mapNotNull { part ->
                val eq = part.indexOf('=')
                if (eq <= 0) null else part.substring(0, eq) to part.substring(eq + 1)
            }.toMap()
            val code = params["pair"]?.filter { it.isDigit() }?.takeIf { CODE.matches(it) } ?: return null
            val ca = params["ca"]?.lowercase(Locale.ROOT)?.takeIf { it.isNotEmpty() }
            if (ca != null && !SHA256.matches(ca)) return null
            // The desktop's iroh id, to reach it from anywhere (newer DDMs).
            val node = params["node"]?.trim()?.takeIf { NODE.matches(it) }
            return PairingLink(host, port, code, ca, node)
        }

        /**
         * A link from a typed address (`192.168.1.20:8463`, `https://…/`, `[fd00::2]:8463`, the
         * port optional) and code (spaces and dashes allowed); no authority pin.
         */
        fun typed(address: String, code: String): PairingLink? {
            val digits = code.filter { it.isDigit() }
            if (!CODE.matches(digits)) return null
            var a = address.trim()
            a = a.removePrefix("https://").removePrefix("http://").substringBefore('/').substringBefore('#').trim()
            if (a.isEmpty()) return null
            val (host, port) = when {
                a.startsWith('[') -> {
                    val close = a.indexOf(']')
                    if (close <= 1) return null
                    val p = a.substring(close + 1)
                    a.substring(1, close) to (if (p.startsWith(':')) p.drop(1).toIntOrNull() ?: return null else DEFAULT_PORT)
                }
                a.count { it == ':' } == 1 -> a.substringBefore(':') to (a.substringAfter(':').toIntOrNull() ?: return null)
                else -> a to DEFAULT_PORT
            }
            if (host.isBlank() || port !in 1..65535) return null
            return PairingLink(host, port, digits, null)
        }

        /** A SHA-256 as browsers and DDM's Options write it: `AB:CD:…`. */
        fun fingerprint(hex: String): String = hex.uppercase(Locale.ROOT).chunked(2).joinToString(":")
    }
}
