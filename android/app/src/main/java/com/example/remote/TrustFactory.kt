package com.example.remote

import android.annotation.SuppressLint
import okhttp3.OkHttpClient
import java.io.ByteArrayInputStream
import java.net.InetAddress
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/**
 * Builds OkHttp clients for DDM desktop communication:
 * 1. [createBootstrapCaClient]: accepts any certificate strictly for the single `GET /ca.crt`
 *    request during initial pairing before the CA fingerprint is verified.
 * 2. [createPinnedClient]: trusts ONLY the paired computer's own Certificate Authority DER
 *    and verifies the server certificate's SAN IP/DNS entries.
 */
object TrustFactory {

    fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun constantTimeEquals(a: String, b: String): Boolean {
        return MessageDigest.isEqual(
            a.lowercase().toByteArray(Charsets.UTF_8),
            b.lowercase().toByteArray(Charsets.UTF_8)
        )
    }

    @SuppressLint("CustomX509TrustManager", "TrustAllX509TrustManager")
    fun createBootstrapCaClient(): OkHttpClient {
        val trustAll = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
            override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val sslContext = SSLContext.getInstance("TLS").apply {
            init(null, arrayOf(trustAll), SecureRandom())
        }
        return OkHttpClient.Builder()
            .sslSocketFactory(sslContext.socketFactory, trustAll)
            .hostnameVerifier { _, _ -> true }
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(12, TimeUnit.SECONDS)
            .build()
    }

    fun createPinnedClient(caDerBytes: ByteArray): OkHttpClient {
        val certFactory = CertificateFactory.getInstance("X.509")
        val caCert = ByteArrayInputStream(caDerBytes).use {
            certFactory.generateCertificate(it) as X509Certificate
        }

        val keyStore = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
            load(null, null)
            setCertificateEntry("ddm-ca", caCert)
        }
        val tmf = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm()).apply {
            init(keyStore)
        }
        val trustManager = tmf.trustManagers.filterIsInstance<X509TrustManager>().first()

        val sslContext = SSLContext.getInstance("TLS").apply {
            init(null, arrayOf(trustManager), SecureRandom())
        }

        return OkHttpClient.Builder()
            .sslSocketFactory(sslContext.socketFactory, trustManager)
            .hostnameVerifier(sanAwareHostnameVerifier())
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .writeTimeout(30, TimeUnit.SECONDS)
            .build()
    }

    /**
     * Verifies [hostname] against the leaf certificate's Subject Alternative Names (IPv4/IPv6/DNS).
     * DDM names its local IP addresses in the leaf certificate SANs and re-issues it under the
     * same CA whenever network interfaces change.
     */
    internal fun sanAwareHostnameVerifier(): HostnameVerifier = HostnameVerifier { hostname, session ->
        val peerCert = session.peerCertificates.firstOrNull() as? X509Certificate
            ?: return@HostnameVerifier false
        val normalizedHost = hostname.trim().removePrefix("[").removeSuffix("]")
        val altNames = runCatching { peerCert.subjectAlternativeNames }.getOrNull() ?: emptyList()

        val targetIp = runCatching {
            if (isIpLiteral(normalizedHost)) InetAddress.getByName(normalizedHost) else null
        }.getOrNull()

        for (entry in altNames) {
            if (entry.size < 2) continue
            val type = entry[0] as? Int ?: continue
            val value = entry[1] as? String ?: continue
            when (type) {
                7 -> { // iPAddress
                    val certIp = runCatching { InetAddress.getByName(value) }.getOrNull()
                    if (targetIp != null && certIp != null && targetIp == certIp) {
                        return@HostnameVerifier true
                    }
                    if (value.equals(normalizedHost, ignoreCase = true)) {
                        return@HostnameVerifier true
                    }
                }
                2 -> { // dNSName
                    if (matchesDnsPattern(normalizedHost, value)) {
                        return@HostnameVerifier true
                    }
                }
            }
        }
        false
    }

    private fun isIpLiteral(host: String): Boolean {
        return host.contains(':') || host.all { it.isDigit() || it == '.' }
    }

    private fun matchesDnsPattern(host: String, pattern: String): Boolean {
        if (pattern.equals(host, ignoreCase = true)) return true
        if (pattern.startsWith("*.")) {
            val suffix = pattern.substring(1).lowercase()
            return host.lowercase().endsWith(suffix) &&
                host.count { it == '.' } == suffix.count { it == '.' }
        }
        return false
    }
}
