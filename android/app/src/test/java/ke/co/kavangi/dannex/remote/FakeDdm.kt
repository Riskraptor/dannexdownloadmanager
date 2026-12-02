package ke.co.kavangi.dannex.remote

import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import java.util.concurrent.ConcurrentLinkedQueue

/**
 * A fake DDM remote control: HTTPS under its own authority (root → issuer → server certificate,
 * as `crates/remote/src/certs.rs` makes them), answering every endpoint with the desktop's
 * shapes and error codes. Tests change [route] to answer otherwise.
 */
class FakeDdm(
    val root: HeldCertificate = authority("TEST-PC"),
    issuer: HeldCertificate = issuerOf(root),
) {
    val server = MockWebServer()
    val requests = ConcurrentLinkedQueue<RecordedRequest>()
    var token = "secret-token-1"
    var leaf: HeldCertificate = leafOf(issuer)
        private set
    private var issuerCert = issuer

    /** The answer for a request (method and path); null: the default ones. */
    @Volatile
    var route: (RecordedRequest) -> MockResponse? = { null }

    val host: String get() = server.hostName
    val port: Int get() = server.port

    fun start(): FakeDdm {
        useCertificate(leaf)
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requests += request
                return route(request) ?: answer(request)
            }
        }
        server.start()
        return this
    }

    /** Serve with [cert] from now on (DDM re-issues its certificate when its addresses change). */
    fun useCertificate(cert: HeldCertificate, chain: HeldCertificate = issuerCert) {
        leaf = cert
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert, chain.certificate).build().sslSocketFactory())
    }

    private fun json(code: Int, body: String) =
        MockResponse.Builder().code(code).addHeader("Content-Type", "application/json").body(body).build()

    private fun authorized(r: RecordedRequest) = r.headers["Authorization"] == "Bearer $token"

    private fun answer(r: RecordedRequest): MockResponse {
        val path = r.url.encodedPath
        if (path == "/ca.crt") {
            return MockResponse.Builder().code(200).addHeader("Content-Type", "application/x-x509-ca-cert")
                .body(okio.Buffer().write(root.certificate.encoded)).build()
        }
        if (path == "/api/pair") {
            val body = r.body?.utf8().orEmpty()
            return if (body.contains("\"12345678\"")) {
                json(200, """{"token":"$token","id":"dev-1","name":"Test phone"}""")
            } else {
                json(403, """{"error":"wrong code","code":"wrong-code","left":3}""")
            }
        }
        if (!authorized(r)) return json(401, """{"error":"not paired","code":"not-paired"}""")
        return when (path) {
            "/api/list" -> json(200, LIST)
            "/api/add", "/api/torrent" -> json(200, """{"id":42,"pending":false}""")
            "/api/share" -> json(200, if (r.body?.utf8()?.contains("\"quality\":\"\"") == true && r.body?.utf8()?.contains("youtube") == true) """{"video":true}""" else """{"id":43}""")
            "/api/act", "/api/queue" -> json(200, """{"done":[1],"skipped":[]}""")
            "/api/sent/done", "/api/forget" -> MockResponse.Builder().code(204).build()
            else -> MockResponse.Builder().code(404).build()
        }
    }

    fun close() = server.close()

    companion object {
        /** A list as DDM 2.1 answers it (ids are numbers, a size may be null). */
        val LIST = """
            {"downloads":[
              {"id":1,"file":"Big Buck Bunny.mp4","url":"https://x.test/bbb.mp4","path":"","status":"Downloading","size":1000000,"downloaded":250000,"speed":50000,"added":"2026-12-02 10:00","category":"Video","error":null},
              {"id":2,"file":"notes.pdf","url":"https://x.test/n.pdf","path":"","status":"Complete","size":2048,"downloaded":2048,"speed":0,"added":null,"category":"Documents"},
              {"id":3,"file":"unknown","url":"https://x.test/u","path":"","status":"Error","size":null,"downloaded":0,"speed":0,"category":"General","error":"The server refused"}
            ],
            "speed":50000,
            "queues":[{"name":"Main queue","running":true,"ids":[1]},{"name":"Synchronization queue","running":false,"ids":[]}],
            "categories":[{"key":"General","name":"General"},{"key":"Video","name":"Video"}],
            "free":123456789,
            "sent":[{"id":"s1","name":"app.apk","size":5000,"url":"/get/s1/key/app.apk"}]}
        """.trimIndent()

        fun authority(name: String): HeldCertificate = HeldCertificate.Builder()
            .certificateAuthority(1)
            .commonName("Dannex Download Manager ($name)")
            .organizationalUnit("Dannex Download Manager")
            .build()

        fun issuerOf(root: HeldCertificate): HeldCertificate =
            HeldCertificate.Builder().certificateAuthority(0).commonName("DDM issuer").signedBy(root).build()

        fun leafOf(issuer: HeldCertificate, vararg names: String): HeldCertificate = HeldCertificate.Builder()
            .commonName("ddm")
            .apply { (names.toList().ifEmpty { listOf("localhost", "127.0.0.1") }).forEach { addSubjectAlternativeName(it) } }
            .signedBy(issuer)
            .build()
    }
}
