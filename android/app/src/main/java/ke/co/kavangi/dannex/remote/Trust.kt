package ke.co.kavangi.dannex.remote

import android.annotation.SuppressLint
import okhttp3.OkHttpClient
import java.io.ByteArrayInputStream
import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.CertPathValidator
import java.security.cert.CertificateFactory
import java.security.cert.PKIXParameters
import java.security.cert.TrustAnchor
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/**
 * What this phone trusts for a paired computer: that computer's DDM certificate authority and
 * nothing else (not the system's authorities). DDM names its addresses in its certificate and
 * makes a new one under the same authority when they change, so the address is checked as any
 * HTTPS client checks it (OkHttp's own host name verifier, IP addresses included).
 */
object Trust {

    fun sha256Hex(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    /** Two hex digests compared in constant time, letter case aside. */
    fun sameDigest(a: String, b: String): Boolean =
        MessageDigest.isEqual(a.lowercase().toByteArray(), b.lowercase().toByteArray())

    fun certificate(der: ByteArray): X509Certificate =
        CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(der)) as X509Certificate

    /** A trust manager that trusts [caDer] alone. */
    fun trustManagerFor(caDer: ByteArray): X509TrustManager {
        val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, null)
            setCertificateEntry("ddm-ca", certificate(caDer))
        }
        val tmf = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm()).apply { init(store) }
        return tmf.trustManagers.filterIsInstance<X509TrustManager>().first()
    }

    /** [base] (its connection pool and threads shared) trusting only [caDer]. */
    fun pinnedClient(base: OkHttpClient, caDer: ByteArray): OkHttpClient {
        val tm = trustManagerFor(caDer)
        val ssl = SSLContext.getInstance("TLS").apply { init(null, arrayOf(tm), null) }
        return base.newBuilder().sslSocketFactory(ssl.socketFactory, tm).build()
    }

    /**
     * Accepts any certificate and keeps the chain it was shown: only for the one request that
     * fetches a computer's authority while pairing, which is checked before anything is sent.
     */
    @SuppressLint("CustomX509TrustManager", "TrustAllX509TrustManager")
    class Recorder : X509TrustManager {
        @Volatile
        var chain: List<X509Certificate> = emptyList()
            private set

        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            this.chain = chain?.toList().orEmpty()
        }

        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    @SuppressLint("BadHostnameVerifier")
    fun bootstrapClient(base: OkHttpClient, recorder: Recorder): OkHttpClient {
        val ssl = SSLContext.getInstance("TLS").apply { init(null, arrayOf(recorder), null) }
        return base.newBuilder()
            .sslSocketFactory(ssl.socketFactory, recorder)
            .hostnameVerifier { _, _ -> true }
            // A fresh connection: never one already made under another trust.
            .connectionPool(okhttp3.ConnectionPool())
            .build()
    }

    /** Whether the server's [chain] (leaf first) is vouched for by [caDer]. */
    fun chainsTo(chain: List<X509Certificate>, caDer: ByteArray): Boolean = runCatching {
        val ca = certificate(caDer)
        val path = chain.filterNot { it.encoded.contentEquals(ca.encoded) }
        if (path.isEmpty()) return false
        val certPath = CertificateFactory.getInstance("X.509").generateCertPath(path)
        val params = PKIXParameters(setOf(TrustAnchor(ca, null))).apply { isRevocationEnabled = false }
        CertPathValidator.getInstance("PKIX").validate(certPath, params)
        true
    }.getOrDefault(false)

    /**
     * The computer's own name, as its authority carries it: DDM names it
     * "Dannex Download Manager (NAME)" (`crates/remote/src/certs.rs`); null when it doesn't.
     */
    fun computerName(caDer: ByteArray): String? = runCatching {
        val dn = certificate(caDer).subjectX500Principal.getName(javax.security.auth.x500.X500Principal.RFC2253)
        val cn = Regex("""(?:^|,)CN=((?:\\.|[^,])*)""").find(dn)?.groupValues?.get(1)?.replace("\\", "")
        Regex("""\(([^()]+)\)\s*$""").find(cn ?: "")?.groupValues?.get(1)?.trim()?.takeIf { it.isNotEmpty() }
    }.getOrNull()
}
