package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The phone against a fake DDM: pairing, the authority pin, every endpoint and error. */
class RemoteClientTest {
    private lateinit var ddm: FakeDdm
    private val client = RemoteClient()

    @Before
    fun up() {
        ddm = FakeDdm().start()
    }

    @After
    fun down() = ddm.close()

    private fun authority(): Authority = runBlocking { (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value }

    private fun target() = authority().let { Target(ddm.host, ddm.port, it.der, it.sha256, ddm.token) }

    @Test
    fun the_authority_is_the_one_the_code_pins() = runBlocking {
        val a = authority()
        assertEquals(Trust.sha256Hex(ddm.root.certificate.encoded), a.sha256)
        assertTrue(Trust.sameDigest(a.sha256, a.sha256.uppercase()))
        assertEquals("TEST-PC", Trust.computerName(a.der))
        // The fingerprint people compare is the server certificate's, as Options → Remote shows it.
        assertEquals(PairingLink.fingerprint(Trust.sha256Hex(ddm.leaf.certificate.encoded)), a.serverFingerprint)
    }

    @Test
    fun an_authority_that_doesnt_vouch_for_the_server_is_refused() = runBlocking {
        // A server under one authority handing out another's certificate (a copy taken elsewhere).
        val other = FakeDdm.authority("OTHER")
        ddm.route = { r ->
            if (r.url.encodedPath == "/ca.crt") MockResponse.Builder().body(okio.Buffer().write(other.certificate.encoded)).build() else null
        }
        val r = client.fetchAuthority(ddm.host, ddm.port)
        assertEquals(Failure.UNTRUSTED, (r as RemoteResult.Err).failure)
    }

    @Test
    fun pairing_gives_the_token_and_sends_no_origin() = runBlocking {
        val a = authority()
        val r = client.pair(ddm.host, ddm.port, a, "12345678", "Galaxy S23 Ultra")
        assertEquals(ddm.token, (r as RemoteResult.Ok).value.token)
        assertEquals("dev-1", r.value.id)
        val req = ddm.requests.last { it.url.encodedPath == "/api/pair" }
        assertNull(req.headers["Origin"])
        assertEquals("""{"code":"12345678","name":"Galaxy S23 Ultra"}""", req.body?.utf8())
    }

    @Test
    fun pairing_errors_are_told_apart() = runBlocking {
        val a = authority()
        val wrong = client.pair(ddm.host, ddm.port, a, "00000000", "p") as RemoteResult.Err
        assertEquals(Failure.WRONG_CODE, wrong.failure)
        assertEquals(3, wrong.left)
        for ((code, body, failure) in listOf(
            Triple(410, """{"error":"no code","code":"no-code"}""", Failure.NO_CODE),
            Triple(429, """{"error":"too soon","code":"too-soon"}""", Failure.TOO_SOON),
        )) {
            ddm.route = { MockResponse.Builder().code(code).body(body).build() }
            assertEquals(failure, (client.pair(ddm.host, ddm.port, a, "12345678", "p") as RemoteResult.Err).failure)
        }
    }

    @Test
    fun the_list_in_the_desktops_shape() = runBlocking {
        val l = (client.list(target()) as RemoteResult.Ok).value
        assertEquals(3, l.downloads.size)
        assertEquals(1L, l.downloads[0].id)
        assertTrue(l.downloads[0].isRunning)
        assertTrue(l.downloads[1].isDone)
        assertNull(l.downloads[2].size)
        assertEquals("The server refused", l.downloads[2].error)
        assertEquals(listOf(1L), l.queues[0].ids)
        assertEquals(123456789L, l.free)
        assertEquals("s1", l.sent.single().id)
        val req = ddm.requests.last { it.url.encodedPath == "/api/list" }
        assertEquals("Bearer ${ddm.token}", req.headers["Authorization"])
        assertNull(req.headers["Origin"])
    }

    @Test
    fun errors_answered_with_200_are_errors() = runBlocking {
        val t = target()
        ddm.route = { MockResponse.Builder().code(200).body("""{"error":"the remote control is off","code":"remote-off"}""").build() }
        assertEquals(Failure.REMOTE_OFF, (client.list(t) as RemoteResult.Err).failure)
    }

    @Test
    fun forgotten_and_busy() = runBlocking {
        val t = target()
        assertEquals(Failure.NOT_PAIRED, (client.list(t.copy(token = "wrong")) as RemoteResult.Err).failure)
        ddm.route = { MockResponse.Builder().code(503).body("""{"error":"no answer","code":"no-answer"}""").build() }
        assertEquals(Failure.BUSY, (client.list(t) as RemoteResult.Err).failure)
    }

    @Test
    fun a_new_certificate_under_the_same_authority_is_trusted() = runBlocking {
        val t = target()
        assertTrue(client.list(t) is RemoteResult.Ok)
        // DDM's addresses changed: it answers elsewhere with a new server certificate (and a new
        // issuer) under the same authority.
        val moved = FakeDdm(root = ddm.root).start()
        try {
            assertTrue(client.list(t.copy(port = moved.port)) is RemoteResult.Ok)
        } finally {
            moved.close()
        }
    }

    @Test
    fun another_authority_is_refused() = runBlocking {
        val t = target()
        // Another DDM (or not DDM) answering at that address.
        val stranger = FakeDdm().start()
        try {
            assertEquals(Failure.UNTRUSTED, (client.list(t.copy(port = stranger.port)) as RemoteResult.Err).failure)
        } finally {
            stranger.close()
        }
    }

    @Test
    fun every_action_is_sent_as_the_desktop_reads_it() = runBlocking {
        val t = target()
        assertEquals(42L, (client.add(t, "https://x.test/a.zip", "Video", null, true) as RemoteResult.Ok).value.id)
        assertEquals("""{"url":"https://x.test/a.zip","category":"Video","start":true}""",
            ddm.requests.last { it.url.encodedPath == "/api/add" }.body?.utf8())
        assertTrue(client.act(t, "pause", listOf(1, 2)) is RemoteResult.Ok)
        assertEquals("""{"action":"pause","ids":[1,2]}""", ddm.requests.last { it.url.encodedPath == "/api/act" }.body?.utf8())
        assertTrue(client.queue(t, "Main queue", false) is RemoteResult.Ok)
        assertEquals("""{"name":"Main queue","start":false}""", ddm.requests.last { it.url.encodedPath == "/api/queue" }.body?.utf8())
        assertTrue(client.sentDone(t, "s1") is RemoteResult.Ok)
        assertTrue(client.forget(t) is RemoteResult.Ok)
        // A video page without a quality: DDM asks for one.
        val video = client.share(t, ShareBody(text = "https://www.youtube.com/watch?v=x"))
        assertTrue((video as RemoteResult.Ok).value.video)
        assertFalse((client.share(t, ShareBody(text = "x", url = "https://x.test/a.zip")) as RemoteResult.Ok).value.video)
    }

    @Test
    fun a_torrent_goes_as_bytes_with_its_choices_in_the_address() = runBlocking {
        val t = target()
        val bytes = "d4:infod4:name3:abcee".toByteArray()
        assertTrue(client.torrent(t, bytes, "Video", "Main queue", false) is RemoteResult.Ok)
        val req = ddm.requests.last { it.url.encodedPath == "/api/torrent" }
        assertEquals("application/x-bittorrent", req.headers["Content-Type"])
        assertEquals("Video", req.url.queryParameter("category"))
        assertEquals("Main queue", req.url.queryParameter("queue"))
        assertEquals("false", req.url.queryParameter("start"))
        assertEquals(Failure.TOO_LARGE, (client.torrent(t, ByteArray(RemoteClient.MAX_TORRENT + 1), null, null, true) as RemoteResult.Err).failure)
    }

    @Test
    fun nobody_there_is_unreachable_or_refused() = runBlocking {
        val t = target()
        ddm.close()
        val f = (client.list(t) as RemoteResult.Err).failure
        assertTrue(f.toString(), f == Failure.REFUSED || f == Failure.UNREACHABLE)
    }
}
