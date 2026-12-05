package ke.co.kavangi.dannex.transfer

import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.remote.FakeDdm
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.RemoteJson
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Target
import ke.co.kavangi.dannex.remote.UploadAnswer
import ke.co.kavangi.dannex.ui.transfer.BatchCount
import ke.co.kavangi.dannex.ui.transfer.batchCount
import ke.co.kavangi.dannex.ui.transfer.outboxGroups
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.security.MessageDigest

/**
 * Sending a file to a computer as one flow, against a fake DDM that behaves as
 * `crates/remote/src/http/uploads.rs`: its checksum sent with it, the person there asked first
 * (`503 waiting-for-ok`, then yes or `403 refused`), a damaged arrival (`422 checksum-mismatch`)
 * sent again once, files sent together as one batch, a folder as a folder.
 */
class SendFlowTest {
    private lateinit var ddm: FakeDdm
    private val client = RemoteClient()
    private lateinit var pc: FakeReceiver

    @Before
    fun up() {
        ddm = FakeDdm().start()
        pc = FakeReceiver()
        ddm.route = pc::answer
    }

    @After
    fun down() = ddm.close()

    private fun target(): Target {
        val a = runBlocking { (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value }
        return Target(ddm.host, ddm.port, a.der, a.sha256, ddm.token)
    }

    private fun sha256(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }

    /** A file of [size] bytes and its send, run against the fake computer. */
    private class Send(size: Int, start: UploadEntity? = null) {
        val bytes = ByteArray(size) { (it * 31 + 7).toByte() }
        var u = start ?: UploadEntity(id = 1, computerId = "pc", uri = "file:///x", name = "Trip.mkv", size = size.toLong(), mime = "video/x-matroska")
        val saved = mutableListOf<UploadEntity>()
        var opened = 0
        var started = 0
    }

    private fun flow(s: Send, t: Target) = SendFlow(
        client,
        target = { t },
        open = {
            s.opened++
            ByteArrayInputStream(s.bytes)
        },
        save = {
            s.u = it
            s.saved += it
        },
        started = { s.started++ },
    )

    private fun posts() = ddm.requests.filter { it.method == "POST" && it.url.encodedPath == "/api/upload" }
    private fun puts() = ddm.requests.filter { it.method == "PUT" }

    private fun bodyOf(r: RecordedRequest) = RemoteJson.parseToJsonElement(r.body!!.utf8()) as JsonObject
    private fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull

    @Test
    fun every_file_goes_with_its_checksum_read_once_and_is_checked_whole() = runBlocking {
        val t = target()
        val s = Send(5 * 1024 * 1024 + 123)
        assertNull(flow(s, t).run(s.u))
        val want = sha256(s.bytes)
        assertEquals(want, s.u.sha256)
        // Posted with it, in the protocol's spelling; no batch or folder for a file alone.
        val body = bodyOf(posts().single())
        assertEquals(want, body.s("sha256"))
        assertNull(body["batch"])
        assertNull(body["batch_files"])
        assertNull(body["folder"])
        // The computer has every byte; the parts went in 4 MB pieces.
        assertArrayEquals(s.bytes, pc.got)
        assertEquals(listOf("bytes 0-4194303/5243003", "bytes 4194304-5243002/5243003"), puts().map { it.headers["Content-Range"] })
        assertEquals("Downloads", s.u.savedIn)
        assertEquals(1, s.started)
        // Read once for the checksum, once to send: never more.
        assertEquals(2, s.opened)
        // A checksum known already (taken while the file was copied) isn't read again.
        val again = Send(10, UploadEntity(id = 2, computerId = "pc", uri = "file:///y", name = "b.bin", size = 10, mime = "x/y"))
        again.u = again.u.copy(sha256 = sha256(again.bytes))
        pc.reset()
        flow(again, t).run(again.u)
        assertEquals(1, again.opened)
    }

    @Test
    fun the_checksum_is_taken_while_a_shared_file_is_copied() {
        val data = ByteArray(700_000) { (it % 251).toByte() }
        val out = ByteArrayOutputStream()
        val hash = Checksums.copy(ByteArrayInputStream(data), out)
        assertArrayEquals(data, out.toByteArray())
        assertEquals(sha256(data), hash)
        assertEquals(hash, Checksums.sha256(ByteArrayInputStream(data)))
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Checksums.sha256(ByteArrayInputStream("abc".toByteArray())))
    }

    @Test
    fun waiting_for_a_yes_is_said_not_failed_then_it_goes_once_they_say_yes() = runBlocking {
        val t = target()
        val s = Send(1000)
        pc.asking = true
        assertEquals(Failure.WAITING_FOR_OK, flow(s, t).run(s.u))
        // The send says what it waits for; nothing was sent meanwhile.
        assertEquals(SendFlow.WAITING_FOR_OK, s.u.error)
        assertTrue(puts().isEmpty())
        assertEquals(0, s.started)
        // Asked again: still waiting (the same question, not a new error).
        assertEquals(Failure.WAITING_FOR_OK, flow(s, t).run(s.u))
        // They said yes: posted again, it goes at once and the wait is no longer said.
        pc.asking = false
        assertNull(flow(s, t).run(s.u))
        assertNull(s.u.error)
        assertArrayEquals(s.bytes, pc.got)
        assertEquals(3, posts().size)
    }

    @Test
    fun a_refusal_says_no_and_nothing_is_sent_or_retried() = runBlocking {
        val t = target()
        val s = Send(1000)
        pc.refused = true
        assertEquals(Failure.SAID_NO, flow(s, t).run(s.u))
        assertEquals(1, posts().size)
        assertTrue(puts().isEmpty())
        assertNull(s.u.remoteId)
    }

    @Test
    fun a_damaged_arrival_is_sent_again_from_the_start_once() = runBlocking {
        val t = target()
        val s = Send(5 * 1024 * 1024)
        pc.corrupt = 1
        assertNull(flow(s, t).run(s.u))
        assertEquals(1, s.u.damaged)
        assertArrayEquals(s.bytes, pc.got)
        // The whole file went twice, each pass from its start; the computer was asked what it had in between.
        assertEquals(4, puts().size)
        assertEquals(listOf(0L, 4194304L, 0L, 4194304L), puts().map { it.headers["Content-Range"]!!.removePrefix("bytes ").substringBefore('-').toLong() })
        assertTrue(ddm.requests.any { it.method == "GET" && it.url.encodedPath == "/api/upload/u1" })
        // Read for its checksum once, then once per pass.
        assertEquals(3, s.opened)
    }

    @Test
    fun damaged_twice_it_stops_and_says_so() = runBlocking {
        val t = target()
        val s = Send(2000)
        pc.corrupt = 5
        assertEquals(Failure.DAMAGED, flow(s, t).run(s.u))
        assertEquals(2, s.u.damaged)
        // Twice, not more.
        assertEquals(2, puts().size)
    }

    @Test
    fun files_sent_together_say_their_batch_and_a_folder_its_folder() = runBlocking {
        val t = target()
        val s = Send(
            10,
            UploadEntity(
                id = 3, computerId = "pc", uri = "file:///z", name = "IMG_1.jpg", size = 10, mime = "image/jpeg",
                folder = "Trip/Day 1", batch = "b0b0b0b0", batchFiles = 12,
            ),
        )
        assertNull(flow(s, t).run(s.u))
        val body = bodyOf(posts().single())
        assertEquals("Trip/Day 1", body.s("folder"))
        assertEquals("b0b0b0b0", body.s("batch"))
        assertEquals("12", body.s("batch_files"))
        assertEquals("IMG_1.jpg", body.s("name"))
    }

    @Test
    fun an_answer_finds_the_send_it_is_about() {
        fun up(id: Long, name: String, size: Long, error: String? = SendFlow.WAITING_FOR_OK) =
            UploadEntity(id = id, computerId = "pc", uri = "", name = name, size = size, mime = "x/y", error = error)
        val sends = listOf(up(1, "a.iso", 10), up(2, "b.iso", 20), up(3, "c.iso", 20), up(4, "d.iso", 30, error = null))
        assertEquals(listOf(1L), Uploads.answeredSends(sends, UploadAnswer("a.iso", 10, true)).map { it.id })
        // The computer cleaned the name: its size alone tells it, when only one waits with it.
        assertEquals(listOf(1L), Uploads.answeredSends(sends, UploadAnswer("a_.iso", 10, true)).map { it.id })
        // Two wait with that size: neither is guessed (each asks again).
        assertTrue(Uploads.answeredSends(sends, UploadAnswer("x.iso", 20, false)).isEmpty())
        assertEquals(listOf(3L), Uploads.answeredSends(sends, UploadAnswer("c.iso", 20, false)).map { it.id })
        // One not waiting for a yes is never touched.
        assertTrue(Uploads.answeredSends(sends, UploadAnswer("d.iso", 30, true)).isEmpty())
    }

    @Test
    fun the_outbox_shows_files_sent_together_as_n_of_n() {
        fun up(id: Long, batch: String?, state: DownloadState, files: Int = 0, folder: String? = null) =
            UploadEntity(id = id, computerId = "pc", uri = "", name = "f$id", size = 1, mime = "x/y", batch = batch, batchFiles = files, state = state, folder = folder)
        val list = listOf(
            up(1, "b1", DownloadState.QUEUED, 4, "Trip/Day 2"),
            up(2, "b1", DownloadState.DONE, 4, "Trip/Day 1"),
            up(3, "b1", DownloadState.RUNNING, 4, "Trip"),
            up(4, null, DownloadState.DONE),
            up(5, null, DownloadState.QUEUED),
            up(6, "b2", DownloadState.DONE, 2),
            up(7, "b2", DownloadState.DONE, 2),
        )
        val groups = outboxGroups(list)
        assertEquals(listOf(listOf(1L, 2L, 3L), listOf(4L, 5L), listOf(6L, 7L)), groups.map { g -> g.map { it.id } })
        // One of the four was sent and cleared from the list: 2 of 4 are there.
        assertEquals(BatchCount(2, 4, "Trip"), batchCount(groups[0]))
        assertEquals(BatchCount(2, 2, null), batchCount(groups[2]))
    }

    /**
     * The computer's side of `/api/upload`, as `crates/remote` answers it: one upload `u1`, its
     * parts written where they go, the SHA-256 checked once it is whole.
     */
    private inner class FakeReceiver {
        @Volatile var asking = false
        @Volatile var refused = false
        /** Passes to damage (a byte changed on the way) before one arrives whole. */
        @Volatile var corrupt = 0
        var got = ByteArray(0)
        private var size = 0
        private var expected: String? = null
        private val have = java.util.BitSet()
        private var started = false

        fun reset() = synchronized(this) {
            started = false
            have.clear()
        }

        private fun json(code: Int, body: String) =
            MockResponse.Builder().code(code).addHeader("Content-Type", "application/json").body(body).build()

        private fun error(code: Int, why: String) = json(code, """{"error":"${why.replace('-', ' ')}","code":"$why"}""")

        /** `have` as DDM says it: "a-b,c-d", inclusive. */
        private fun haveText(): String {
            val out = mutableListOf<String>()
            var a = have.nextSetBit(0)
            while (a >= 0) {
                val b = have.nextClearBit(a)
                out += "$a-${b - 1}"
                a = have.nextSetBit(b)
            }
            return out.joinToString(",")
        }

        private fun whole() = size > 0 && have.cardinality() == size

        private fun status(complete: Boolean = false) = """{"id":"u1","name":"x","size":$size,"have":"${haveText()}","complete":$complete""" +
            (if (complete) ""","saved_in":"Downloads","sha256":"${sha256(got)}"}""" else "}")

        fun answer(r: RecordedRequest): MockResponse? {
            synchronized(this) {
                return when {
                    r.url.encodedPath == "/api/upload" && r.method == "POST" -> post(r)
                    r.url.encodedPath == "/api/upload/u1" && r.method == "GET" -> json(200, status(whole()))
                    r.url.encodedPath == "/api/upload/u1" && r.method == "PUT" -> put(r)
                    else -> null
                }
            }
        }

        private fun post(r: RecordedRequest): MockResponse {
            if (refused) return error(403, "refused")
            if (asking) {
                return MockResponse.Builder().code(503).addHeader("Content-Type", "application/json").addHeader("Retry-After", "5")
                    .body("""{"error":"waiting for ok","code":"waiting-for-ok"}""").build()
            }
            val b = bodyOf(r)
            if (!started) {
                started = true
                size = b.s("size")!!.toInt()
                got = ByteArray(size)
                expected = b.s("sha256")
                have.clear()
            }
            return json(200, status())
        }

        private fun put(r: RecordedRequest): MockResponse {
            val from = r.headers["Content-Range"]!!.removePrefix("bytes ").substringBefore('-').toInt()
            val bytes = r.body!!.toByteArray()
            System.arraycopy(bytes, 0, got, from, bytes.size)
            have.set(from, from + bytes.size)
            if (from == 0 && corrupt > 0) got[0] = (got[0] + 1).toByte()
            if (!whole()) return json(200, status())
            if (expected != null && sha256(got) != expected) {
                // What came is dropped: sent all again.
                if (corrupt > 0) corrupt--
                have.clear()
                return error(422, "checksum-mismatch")
            }
            return json(200, status(complete = true))
        }
    }
}
