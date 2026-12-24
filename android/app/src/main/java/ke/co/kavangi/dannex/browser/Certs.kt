package ke.co.kavangi.dannex.browser

import android.net.http.SslCertificate
import android.net.http.SslError
import android.os.Build
import java.io.ByteArrayInputStream
import java.security.MessageDigest
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.util.Date

/** What is wrong with a site's certificate. */
enum class CertProblem { EXPIRED, TOO_EARLY, OTHER_SITE, UNTRUSTED, INVALID }

/** A certificate as a person reads it. */
data class CertLook(
    /** Who it was given to: the site's name, and the organisation when it names one. */
    val site: String?,
    val organisation: String?,
    val issuer: String?,
    val from: Date?,
    val until: Date?,
    /** The names it is good for (the first few). */
    val names: List<String> = emptyList(),
    val more: Int = 0,
    /** Its SHA-256 fingerprint, in pairs. */
    val fingerprint: String? = null,
)

object Certs {
    private const val NAMES = 6

    fun problem(e: SslError): CertProblem = when {
        e.hasError(SslError.SSL_IDMISMATCH) -> CertProblem.OTHER_SITE
        e.hasError(SslError.SSL_EXPIRED) -> CertProblem.EXPIRED
        e.hasError(SslError.SSL_NOTYETVALID) -> CertProblem.TOO_EARLY
        e.hasError(SslError.SSL_UNTRUSTED) -> CertProblem.UNTRUSTED
        else -> CertProblem.INVALID
    }

    /** The certificate itself: Android 10 gives it; before, it is in what the certificate saves of itself. */
    @Suppress("DEPRECATION")
    fun x509(c: SslCertificate): X509Certificate? = runCatching {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) c.x509Certificate
        else SslCertificate.saveState(c)?.getByteArray("x509-certificate")?.let {
            CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(it)) as X509Certificate
        }
    }.getOrNull()

    fun look(c: SslCertificate): CertLook {
        val x = x509(c)
        val names = x?.let(::names).orEmpty()
        return CertLook(
            site = c.issuedTo?.cName?.takeIf { it.isNotBlank() },
            organisation = c.issuedTo?.oName?.takeIf { it.isNotBlank() },
            issuer = listOfNotNull(c.issuedBy?.oName?.takeIf { it.isNotBlank() }, c.issuedBy?.cName?.takeIf { it.isNotBlank() }).distinct().joinToString(", ").ifEmpty { null },
            from = c.validNotBeforeDate, until = c.validNotAfterDate,
            names = names.take(NAMES), more = (names.size - NAMES).coerceAtLeast(0),
            fingerprint = x?.let { fingerprint(it.encoded) },
        )
    }

    /** The host names in the certificate (kind 2 of its alternative names). */
    private fun names(x: X509Certificate): List<String> = runCatching {
        x.subjectAlternativeNames.orEmpty().filter { it.size >= 2 && it[0] == 2 }.mapNotNull { it[1] as? String }
    }.getOrDefault(emptyList())

    fun fingerprint(der: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(der).joinToString(" ") { "%02X".format(it) }
}
