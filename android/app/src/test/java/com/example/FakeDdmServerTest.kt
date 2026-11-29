package com.example

import com.example.data.PairedComputerEntity
import com.example.remote.DesktopRemoteClient
import com.example.remote.RemoteResult
import com.example.remote.TokenVault
import com.example.remote.TrustFactory
import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress
import java.util.Base64

class FakeDdmServerTest {

    private fun createTestAuthority(): HeldCertificate {
        return HeldCertificate.Builder()
            .certificateAuthority(1)
            .commonName("DDM Test Authority")
            .build()
    }

    private fun createLeafCert(ca: HeldCertificate): HeldCertificate {
        val loopback = InetAddress.getByName("127.0.0.1").hostAddress!!
        return HeldCertificate.Builder()
            .signedBy(ca)
            .addSubjectAlternativeName(loopback)
            .addSubjectAlternativeName("localhost")
            .commonName("DDM Desktop")
            .build()
    }

    @Test
    fun `full pairing flow, CA verification, error cases, and certificate rotation under same CA`() = runTest {
        val ca = createTestAuthority()
        val leaf1 = createLeafCert(ca)
        val server = MockWebServer()
        val serverHandshake1 = HandshakeCertificates.Builder()
            .heldCertificate(leaf1)
            .build()
        server.useHttps(serverHandshake1.sslSocketFactory(), false)
        server.start()

        try {
            val baseUrl = "https://127.0.0.1:${server.port}"
            val tokenVault = TokenVault()
            val client = DesktopRemoteClient(tokenVault)
            val caDer = ca.certificate.encoded
            val expectedSha = TrustFactory.sha256Hex(caDer)

            // 1. Bootstrap CA fetch
            server.enqueue(
                MockResponse()
                    .setResponseCode(200)
                    .setHeader("Content-Type", "application/x-x509-ca-cert")
                    .setBody(okio.Buffer().write(caDer))
            )
            val caRes = client.fetchCaCertificate(baseUrl)
            assertTrue(caRes is RemoteResult.Success)
            assertEquals(expectedSha, (caRes as RemoteResult.Success).data.sha256Hex)

            // 2. Error cases on /api/pair: wrong-code, no-code, too-soon
            server.enqueue(MockResponse().setResponseCode(403).setBody("""{"error":"Wrong code","code":"wrong-code","left":2}"""))
            val wrongRes = client.pair(baseUrl, caDer, "00000000", "Pixel Test")
            assertEquals(RemoteResult.WrongCode(2), wrongRes)

            server.enqueue(MockResponse().setResponseCode(410).setBody("""{"error":"No code","code":"no-code"}"""))
            assertEquals(RemoteResult.NoCode, client.pair(baseUrl, caDer, "12345678", "Pixel Test"))

            server.enqueue(MockResponse().setResponseCode(429).setBody("""{"error":"Too soon","code":"too-soon"}"""))
            assertEquals(RemoteResult.TooSoon, client.pair(baseUrl, caDer, "12345678", "Pixel Test"))

            // 3. Successful pair
            server.enqueue(MockResponse().setResponseCode(200).setBody("""{"token":"tok_abc123","id":"pc-1","name":"Workstation"}"""))
            val pairOk = client.pair(baseUrl, caDer, "12345678", "Pixel Test") as RemoteResult.Success
            assertEquals("tok_abc123", pairOk.data.token)
            assertEquals("pc-1", pairOk.data.id)
            assertEquals("Workstation", pairOk.data.name)

            val enc = tokenVault.encrypt(pairOk.data.token)
            val computer = PairedComputerEntity(
                id = pairOk.data.id,
                name = pairOk.data.name,
                host = "127.0.0.1",
                port = server.port,
                caCertBase64 = Base64.getEncoder().encodeToString(caDer),
                caSha256 = expectedSha,
                encryptedTokenBase64 = enc.ciphertextBase64,
                tokenIvBase64 = enc.ivBase64,
                lastSeenMs = 0L,
                createdAtMs = 0L
            )

            // 4. GET /api/list + verify Bearer token & absence of Origin header
            server.enqueue(
                MockResponse().setResponseCode(200).setBody(
                    """
                    {
                      "downloads":[
                        {"id":"d1","file":"linux.iso","url":"https://example.org/linux.iso","path":"/dl/linux.iso","status":"downloading","size":1048576,"downloaded":524288,"speed":65536,"added":1700000000,"category":"ISO","error":null}
                      ],
                      "speed":65536,
                      "queues":[{"name":"Main","running":true,"ids":["d1"]}],
                      "categories":[{"name":"ISO","extensions":["iso"],"folder":"/dl"}],
                      "free":999999999,
                      "sent":[{"id":"s1","name":"app-release.apk","size":4096,"url":"/get/s1/k1/app-release.apk"}]
                    }
                    """.trimIndent()
                )
            )
            val listRes = client.getList(computer) as RemoteResult.Success
            assertEquals(1, listRes.data.downloads.size)
            assertEquals("linux.iso", listRes.data.downloads.first().file)
            assertEquals(1, listRes.data.sent.size)

            val recordedListReq = server.takeRequest() // CA
            server.takeRequest() // wrong
            server.takeRequest() // no-code
            server.takeRequest() // too-soon
            server.takeRequest() // pair
            val authReq = server.takeRequest()
            assertEquals("Bearer tok_abc123", authReq.getHeader("Authorization"))
            assertNull(authReq.getHeader("Origin"))
            assertEquals("/api/list", authReq.path)

            // 5. /api/share video flow + resend with quality
            server.enqueue(MockResponse().setResponseCode(200).setBody("""{"video":true}"""))
            val shareRes1 = client.share(computer, url = "https://video.example/watch?v=1") as RemoteResult.Success
            assertTrue(shareRes1.data.video)

            server.enqueue(MockResponse().setResponseCode(200).setBody("""{"video":false,"ok":true}"""))
            val shareRes2 = client.share(computer, url = "https://video.example/watch?v=1", quality = "1080") as RemoteResult.Success
            assertFalse(shareRes2.data.video)

            // 6. /api/add, /api/act, /api/queue, /api/sent/done, /api/torrent size guard, /api/forget
            server.enqueue(MockResponse().setResponseCode(200))
            assertTrue(client.addUrl(computer, "https://example.org/file.zip") is RemoteResult.Success)

            server.enqueue(MockResponse().setResponseCode(200))
            assertTrue(client.act(computer, "pause", listOf("d1")) is RemoteResult.Success)

            server.enqueue(MockResponse().setResponseCode(200))
            assertTrue(client.controlQueue(computer, "Main", false) is RemoteResult.Success)

            server.enqueue(MockResponse().setResponseCode(200))
            assertTrue(client.markSentDone(computer, "s1") is RemoteResult.Success)

            val oversized = ByteArray(DesktopRemoteClient.MAX_TORRENT_BYTES + 1)
            assertEquals(RemoteResult.PayloadTooLarge, client.uploadTorrent(computer, oversized))

            server.enqueue(MockResponse().setResponseCode(204))
            assertTrue(client.forget(computer) is RemoteResult.Success)

            // 7. 401 not-paired & 503 no-answer handling
            server.enqueue(MockResponse().setResponseCode(401).setBody("""{"error":"Not paired","code":"not-paired"}"""))
            assertEquals(RemoteResult.NotPaired, client.getList(computer))

            server.enqueue(MockResponse().setResponseCode(503).setBody("""{"error":"Busy","code":"no-answer"}"""))
            assertEquals(RemoteResult.BusyNoAnswer, client.getList(computer))
        } finally {
            server.shutdown()
        }
    }

    @Test
    fun `pinned client accepts rotated leaf certificate signed by same CA`() = runTest {
        val ca = createTestAuthority()
        val caDer = ca.certificate.encoded
        val leafRotated = createLeafCert(ca)

        val server = MockWebServer()
        server.useHttps(
            HandshakeCertificates.Builder().heldCertificate(leafRotated).build().sslSocketFactory(),
            false
        )
        server.start()
        try {
            val tokenVault = TokenVault()
            val client = DesktopRemoteClient(tokenVault)
            val enc = tokenVault.encrypt("tok_rotated")
            val computer = PairedComputerEntity(
                id = "pc-rot",
                name = "Laptop",
                host = "127.0.0.1",
                port = server.port,
                caCertBase64 = Base64.getEncoder().encodeToString(caDer),
                caSha256 = TrustFactory.sha256Hex(caDer),
                encryptedTokenBase64 = enc.ciphertextBase64,
                tokenIvBase64 = enc.ivBase64,
                lastSeenMs = 0L,
                createdAtMs = 0L
            )
            server.enqueue(MockResponse().setResponseCode(200).setBody("""{"downloads":[],"speed":0,"queues":[],"categories":[],"free":100,"sent":[]}"""))
            val res = client.getList(computer)
            assertTrue(res is RemoteResult.Success)
        } finally {
            server.shutdown()
        }
    }
}
