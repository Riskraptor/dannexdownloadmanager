package ke.co.kavangi.dannex.downloads

import android.net.Uri
import ke.co.kavangi.dannex.core.MovableSockets
import ke.co.kavangi.dannex.data.DownloadEntity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okhttp3.OkHttpClient
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.random.Random

/**
 * What real phones do to a download: the network changes under it, a café's Wi-Fi answers with
 * its sign-in page, the server swaps the file, the memory card goes. Each time the bytes already
 * saved are kept and the file ends up the server's, or the reason is said.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class TransferNetworkTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val server = MockWebServer()
    private val requests = ConcurrentLinkedQueue<RecordedRequest>()
    private val data = Random(11).nextBytes(2 * 1024 * 1024 + 77)

    /** Answers instead of the file, while it isn't null. */
    @Volatile
    private var instead: ((RecordedRequest) -> MockResponse?)? = null

    /** The file's answer, changed on its way out. */
    @Volatile
    private var altered: (MockResponse.Builder, RecordedRequest) -> MockResponse.Builder = { b, _ -> b }

    private val files = FakeFiles()

    @Before
    fun up() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requests += request
                instead?.invoke(request)?.let { return it }
                val range = request.headers["Range"]!!.removePrefix("bytes=")
                val from = range.substringBefore('-').toLong()
                val to = range.substringAfter('-').toLongOrNull() ?: (data.size - 1L)
                return altered(
                    MockResponse.Builder().code(206).addHeader("ETag", "\"v1\"")
                        .addHeader("Content-Type", "video/mp4")
                        .addHeader("Content-Range", "bytes $from-$to/${data.size}")
                        .body(Buffer().write(data, from.toInt(), (to - from + 1).toInt())),
                    request,
                ).build()
            }
        }
        server.start()
    }

    @After
    fun down() = server.close()

    private fun item(dir: File, name: String = "sintel.mp4") =
        DownloadEntity(url = server.url("/files/sintel.mp4").toString(), fileName = name, dir = dir.path)

    /** A download of which the first [done] bytes are already on the phone. */
    private fun begun(dir: File, done: Int, validator: String? = "\"v1\""): DownloadEntity {
        val d = item(dir).copy(
            size = data.size.toLong(), resumable = true, validator = validator, mime = "video/mp4", done = done.toLong(),
            segments = Segments.encode(listOf(Segment(0, data.size - 1L, done.toLong()))),
        )
        files.partFile(dir, d.fileName).writeBytes(data.copyOf(done))
        return d
    }

    private fun transfer(
        http: OkHttpClient = OkHttpClient(),
        moves: () -> Int = { 0 },
        allowed: () -> Boolean = { true },
        connections: Int = 1,
    ) = Transfer(
        http = http, limiter = SpeedLimiter(), storage = files, userAgent = "test", connections = connections,
        inUse = { emptySet() }, report = {}, persist = {}, moves = moves, allowed = allowed, backoff = { 20L * it },
    )

    private fun Transfer.Outcome.file() = File((this as Transfer.Outcome.Done).item.let { "${it.dir}/${it.fileName}" })

    @Test
    fun a_network_change_moves_the_connections_at_once_and_goes_on_from_the_last_byte() = runBlocking {
        val sockets = MovableSockets()
        val moved = AtomicInteger()
        // The old network: bytes trickle so slowly that only closing its connections ends them.
        altered = { b, _ -> if (moved.get() == 0) b.throttleBody(32 * 1024, 1, TimeUnit.SECONDS) else b }
        val dir = tmp.newFolder()
        val run = async(Dispatchers.IO) {
            transfer(OkHttpClient.Builder().socketFactory(sockets).build(), moves = moved::get, connections = 2).run(item(dir))
        }
        delay(2_500)
        assertTrue("running on the old network", !run.isCompleted)
        requests.clear()
        val at = System.nanoTime()
        moved.incrementAndGet()
        sockets.closeAll()
        val out = withTimeout(20_000) { run.await() }
        assertTrue("moved within seconds", (System.nanoTime() - at) / 1e9 < 5)
        assertArrayEquals(data, out.file().readBytes())
        assertTrue("went on, not from the start: ${requests.map { it.headers["Range"] }}", requests.none { it.headers["Range"]!!.startsWith("bytes=0-") })
    }

    @Test
    fun nothing_is_asked_over_a_network_the_rules_forbid() = runBlocking {
        val sockets = MovableSockets()
        val moved = AtomicInteger()
        var allowed = true
        altered = { b, _ -> if (moved.get() == 0) b.throttleBody(32 * 1024, 1, TimeUnit.SECONDS) else b }
        val dir = tmp.newFolder()
        val run = async(Dispatchers.IO) {
            transfer(OkHttpClient.Builder().socketFactory(sockets).build(), moves = moved::get, allowed = { allowed }).run(item(dir))
        }
        delay(1_500)
        allowed = false
        requests.clear()
        moved.incrementAndGet()
        sockets.closeAll()
        delay(1_500)
        assertEquals("nothing asked over mobile data", 0, requests.size)
        assertTrue(!run.isCompleted)
        allowed = true
        assertArrayEquals(data, withTimeout(20_000) { run.await() }.file().readBytes())
    }

    @Test
    fun a_sign_in_page_never_replaces_what_was_downloaded() = runBlocking {
        val dir = tmp.newFolder()
        val half = data.size / 2
        instead = { MockResponse.Builder().code(200).addHeader("Content-Type", "text/html").body("<html>Sign in to the café's Wi-Fi</html>").build() }
        val out = withTimeout(60_000) { transfer().run(begun(dir, half)) } as Transfer.Outcome.Failed
        assertEquals(Problem.WEB_PAGE, out.problem)
        assertEquals("the bytes are kept", half.toLong(), out.item.done)
        assertArrayEquals(data.copyOf(half), files.partFile(dir, "sintel.mp4").readBytes())
        // Signed in: it goes on from where it was.
        instead = null
        requests.clear()
        assertArrayEquals(data, withTimeout(20_000) { transfer().run(out.item) }.file().readBytes())
        assertEquals("bytes=$half-${data.size - 1}", requests.first().headers["Range"])
    }

    @Test
    fun a_sign_in_page_is_not_written_over_a_part_not_begun() = runBlocking {
        val dir = tmp.newFolder()
        instead = { MockResponse.Builder().code(200).addHeader("Content-Type", "text/html").body("<html>Sign in</html>").build() }
        val out = withTimeout(60_000) { transfer().run(begun(dir, 0)) } as Transfer.Outcome.Failed
        assertEquals(Problem.WEB_PAGE, out.problem)
        assertEquals(0L, out.item.done)
    }

    @Test
    fun another_file_behind_the_same_address_is_noticed_by_its_length() = runBlocking {
        val dir = tmp.newFolder()
        // No ETag and no date were given: only the length tells.
        altered = { b, r -> b.setHeader("Content-Range", r.headers["Range"]!!.removePrefix("bytes=").let { "bytes $it/${data.size + 4096}" }).removeHeader("ETag") }
        val out = withTimeout(20_000) { transfer().run(begun(dir, 1000, validator = null)) } as Transfer.Outcome.Failed
        assertEquals(Problem.CHANGED, out.problem)
        assertEquals(0L, out.item.done)
    }

    @Test
    fun another_file_behind_the_same_address_is_noticed_by_its_tag() = runBlocking {
        val dir = tmp.newFolder()
        // A server that takes no notice of If-Range: its answer's own tag tells.
        altered = { b, _ -> b.setHeader("ETag", "\"v2\"") }
        val out = withTimeout(20_000) { transfer().run(begun(dir, 1000)) } as Transfer.Outcome.Failed
        assertEquals(Problem.CHANGED, out.problem)
    }

    @Test
    fun bytes_from_another_place_are_not_written() = runBlocking {
        val dir = tmp.newFolder()
        // The first answer starts at 0 whatever was asked; the next one is right.
        val wrong = AtomicInteger(1)
        instead = {
            if (wrong.getAndDecrement() > 0) {
                MockResponse.Builder().code(206).addHeader("ETag", "\"v1\"").addHeader("Content-Type", "video/mp4")
                    .addHeader("Content-Range", "bytes 0-${data.size - 1}/${data.size}").body(Buffer().write(data)).build()
            } else {
                null
            }
        }
        assertArrayEquals(data, withTimeout(30_000) { transfer().run(begun(dir, 5000)) }.file().readBytes())
    }

    @Test
    fun a_line_that_drops_again_and_again_still_brings_the_file() = runBlocking {
        val dir = tmp.newFolder()
        // Each answer ends after 200 KB, more often than a connection's tries allow in a row.
        altered = { b, r ->
            val from = r.headers["Range"]!!.removePrefix("bytes=").substringBefore('-').toInt()
            val n = minOf(200 * 1024, data.size - from)
            if (from + n >= data.size) b else b.body(Buffer().write(data, from, n)).onResponseEnd(SocketEffect.ShutdownConnection)
                .setHeader("Content-Length", (data.size - from).toString())
        }
        val out = withTimeout(60_000) { transfer().run(item(dir)) }
        assertArrayEquals(data, out.file().readBytes())
        assertTrue("dropped more often than the tries in a row: ${requests.size}", requests.size > Transfer.CONNECTION_RETRIES + 1)
    }

    @Test
    fun what_came_before_the_line_went_is_kept_for_the_next_try() = runBlocking {
        val dir = tmp.newFolder()
        // 300 KB come, then nothing but errors.
        altered = { b, _ -> b.body(Buffer().write(data, 0, 300 * 1024)).onResponseEnd(SocketEffect.ShutdownConnection).setHeader("Content-Length", data.size.toString()) }
        instead = { if (requests.size > 1) MockResponse.Builder().code(503).build() else null }
        val out = withTimeout(30_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.SERVER, out.problem)
        assertEquals(300L * 1024, out.item.done)
        instead = null
        altered = { b, _ -> b }
        requests.clear()
        assertArrayEquals(data, withTimeout(20_000) { transfer().run(out.item) }.file().readBytes())
        assertEquals("bytes=${300 * 1024}-${data.size - 1}", requests.first().headers["Range"])
    }

    @Test
    fun a_server_that_gives_nothing_is_not_asked_without_end() = runBlocking {
        val dir = tmp.newFolder()
        instead = { r ->
            val range = r.headers["Range"]!!.removePrefix("bytes=")
            MockResponse.Builder().code(206).addHeader("ETag", "\"v1\"").addHeader("Content-Type", "video/mp4")
                .addHeader("Content-Range", "bytes $range/${data.size}").body("").build()
        }
        val out = withTimeout(60_000) { transfer().run(begun(dir, 1000)) } as Transfer.Outcome.Failed
        assertEquals(Problem.NETWORK, out.problem)
        assertTrue("asked ${requests.size} times", requests.size <= Transfer.CONNECTION_RETRIES + 1)
        assertEquals(1000L, out.item.done)
    }

    @Test
    fun the_memory_card_taken_out_is_said_as_storage_and_keeps_the_progress() = runBlocking {
        val dir = tmp.newFolder()
        files.gone = true
        val d = begun(dir, 5000)
        val out = withTimeout(20_000) { transfer().run(d) } as Transfer.Outcome.Failed
        assertEquals(Problem.STORAGE, out.problem)
        assertEquals("kept for when the card is back", 5000L, out.item.done)
        assertEquals("nothing asked of the server meanwhile", 0, requests.size)
        files.gone = false
        assertArrayEquals(data, withTimeout(20_000) { transfer().run(out.item) }.file().readBytes())
    }

    @Test
    fun a_memory_card_is_written_front_to_back() = runBlocking {
        files.card = true
        val out = transfer(connections = 4).run(item(tmp.newFolder()))
        assertArrayEquals(data, out.file().readBytes())
        assertEquals("one connection, from the start", listOf("bytes=0-"), requests.map { it.headers["Range"] })
    }

    @Test
    fun a_folder_that_stops_taking_bytes_is_said_at_once() = runBlocking {
        val dir = tmp.newFolder()
        files.writeFails = IOException("write failed: EIO (I/O error)")
        val out = withTimeout(5_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.STORAGE, out.problem)
    }

    @Test
    fun a_phone_that_fills_up_meanwhile_is_said_at_once() = runBlocking {
        val dir = tmp.newFolder()
        files.writeFails = IOException("write failed: ENOSPC (No space left on device)")
        val out = withTimeout(5_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.DISK_FULL, out.problem)
    }

    @Test
    fun a_folder_whose_permission_was_taken_back_is_said_not_crashed() = runBlocking {
        val dir = tmp.newFolder()
        files.openFails = IllegalArgumentException("Failed to determine if 1234-5678:Download is child of 1234-5678:")
        val out = withTimeout(20_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.STORAGE, out.problem)
    }
}
