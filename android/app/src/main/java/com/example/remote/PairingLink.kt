package com.example.remote

import java.net.URI
import java.util.Locale

/**
 * Parsed DDM pairing link from QR code or shared/pasted text:
 * `https://HOST:PORT/#pair=CODE&ca=SHA256`
 *
 * Older desktop builds omit `&ca=SHA256`, in which case [caSha256] is null and the user
 * must visually confirm the computer's SHA-256 fingerprint before trusting the authority.
 */
data class PairingLink(
    val host: String,
    val port: Int,
    val code: String,
    val caSha256: String?
) {
    val baseUrl: String
        get() = if (host.contains(':') && !host.startsWith('[')) {
            "https://[$host]:$port"
        } else {
            "https://$host:$port"
        }

    companion object {
        private val codeRegex = Regex("""^\d{8}$""")
        private val sha256Regex = Regex("""^[0-9a-fA-F]{64}$""")

        fun parse(raw: String): PairingLink? {
            val trimmed = raw.trim()
            if (trimmed.isEmpty()) return null

            val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
            if (!uri.scheme.equals("https", ignoreCase = true)) return null
            val rawHost = uri.host?.trim()?.takeIf { it.isNotEmpty() } ?: return null
            val host = rawHost.removePrefix("[").removeSuffix("]")
            val port = if (uri.port > 0) uri.port else 443
            val fragment = uri.rawFragment ?: return null

            val params = parseFragmentParams(fragment)
            val code = params["pair"]?.trim() ?: return null
            if (!codeRegex.matches(code)) return null

            val ca = params["ca"]?.trim()?.lowercase(Locale.ROOT)?.takeIf { it.isNotEmpty() }
            if (ca != null && !sha256Regex.matches(ca)) return null

            return PairingLink(
                host = host,
                port = port,
                code = code,
                caSha256 = ca
            )
        }

        fun fromManualInput(hostAndPort: String, code: String): PairingLink? {
            val cleanCode = code.filter { it.isDigit() }
            if (!codeRegex.matches(cleanCode)) return null

            val trimmedHost = hostAndPort.trim()
                .removePrefix("https://")
                .removePrefix("http://")
                .substringBefore('/')
                .trim()
            if (trimmedHost.isEmpty()) return null

            // Handle [IPv6]:port or host:port
            val (host, port) = if (trimmedHost.startsWith('[')) {
                val closeIdx = trimmedHost.indexOf(']')
                if (closeIdx <= 1) return null
                val ipv6 = trimmedHost.substring(1, closeIdx)
                val portPart = trimmedHost.substring(closeIdx + 1)
                val parsedPort = if (portPart.startsWith(':')) {
                    portPart.drop(1).toIntOrNull() ?: return null
                } else {
                    8463
                }
                ipv6 to parsedPort
            } else {
                val colonCount = trimmedHost.count { it == ':' }
                if (colonCount == 1) {
                    val h = trimmedHost.substringBefore(':').trim()
                    val p = trimmedHost.substringAfter(':').trim().toIntOrNull() ?: return null
                    h to p
                } else {
                    trimmedHost to 8463
                }
            }

            if (host.isEmpty() || port !in 1..65535) return null
            return PairingLink(host = host, port = port, code = cleanCode, caSha256 = null)
        }

        private fun parseFragmentParams(fragment: String): Map<String, String> {
            return fragment.split('&')
                .mapNotNull { part ->
                    val eqIdx = part.indexOf('=')
                    if (eqIdx <= 0) null
                    else part.substring(0, eqIdx) to part.substring(eqIdx + 1)
                }
                .toMap()
        }

        fun formatFingerprint(hexSha256: String): String {
            return hexSha256
                .uppercase(Locale.ROOT)
                .chunked(2)
                .joinToString(":")
        }
    }
}
