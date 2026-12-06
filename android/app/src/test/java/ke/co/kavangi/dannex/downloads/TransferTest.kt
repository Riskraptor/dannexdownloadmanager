package ke.co.kavangi.dannex.downloads

import android.net.Uri
import ke.co.kavangi.dannex.data.DownloadEntity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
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
import java.util.concurrent.ConcurrentLinkedQueue
import kotlin.random.Random

/**
 * The phone's download engine against a server that serves byte ranges: several connections,
 * the same bytes as the server's, resume after a stop, a file that changed, a server without ranges.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class TransferTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val server = MockWebServer()
    private val requests = ConcurrentLinkedQueue<RecordedRequest>()
    private val data = Random(7).nextBytes(3 * 1024 * 1024 + 123)
    private var etag = "\"v1\""
    private var ranges = true
    private var slow = false

    /** Room left on the fake disk (bytes); null: plenty. */
    private var room: Long? = null

    /** The fake folder can't hold a file this large (a memory card's 4 GB). */
    private var tooBig = false

    /** Files kept in a temporary folder, finished by renaming the part file. */
    private val files = object : DownloadFiles {
        override fun partFile(dir: File, name: String) = File(dir, "$name.ddm.part")
        override fun partExists(item: DownloadEntity) = partFile(File(item.dir), item.fileName).exists()
        override fun openPart(item: DownloadEntity, fresh: Boolean): Pair<DownloadEntity, DownloadFiles.Part> {
            val f = partFile(File(item.dir), item.fileName)
            if (fresh) f.delete()
            val raf = java.io.RandomAccessFile(f, "rw")
            return item to DownloadFiles.Part(raf.channel, raf)
        }
        override fun deletePart(item: DownloadEntity) {
            partFile(File(item.dir), item.fileName).delete()
        }
        override fun reserve(item: DownloadEntity, part: DownloadFiles.Part, size: Long, done: Long) {
            if (tooBig) throw DownloadFiles.NoRoom(true, "EFBIG (File too large)")
            room?.let { if (size - done > it) throw DownloadFiles.NoRoom(false, "ENOSPC (No space left on device)") }
        }
        override fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String?) = name
        override suspend fun finish(item: DownloadEntity, inUse: Set<String>): DownloadFiles.Saved {
            val f = File(item.dir, item.fileName)
            partFile(File(item.dir), item.fileName).renameTo(f)
            return DownloadFiles.Saved(f, Uri.fromFile(f), item.fileName)
        }
    }

    @Before
    fun up() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requests += request
                if (request.url.encodedPath != "/files/sintel-trailer.bin") return MockResponse.Builder().code(404).build()
                val range = request.headers["Range"]?.removePrefix("bytes=")
                val ifRange = request.headers["If-Range"]
                val whole = !ranges || range == null || (ifRange != null && ifRange != etag)
                val b = MockResponse.Builder().addHeader("ETag", etag).addHeader("Content-Type", "application/octet-stream")
                if (whole) return b.code(200).body(Buffer().write(data)).build()
                val from = range.substringBefore('-').toLong()
                val to = range.substringAfter('-').toLongOrNull() ?: (data.size - 1L)
                return b.code(206)
                    .addHeader("Content-Range", "bytes $from-$to/${data.size}")
                    .body(Buffer().write(data, from.toInt(), (to - from + 1).toInt()))
                    .build()
            }
        }
        server.start()
    }

    @After
    fun down() = server.close()

    private fun item(dir: File) = DownloadEntity(url = server.url("/files/sintel-trailer.bin").toString(), fileName = "download", dir = dir.path)

    private fun transfer(saved: MutableList<DownloadEntity> = mutableListOf(), connections: Int = 4) = Transfer(
        http = OkHttpClient(),
        // Slow (the app's own limit, 400 KB/s): a stop after 4 s comes about halfway.
        limiter = SpeedLimiter().apply { if (slow) setLimitKbps(400) },
        storage = files,
        userAgent = "test",
        connections = connections,
        inUse = { emptySet() },
        report = {},
        persist = { synchronized(saved) { saved += it } },
    )

    @Test
    fun several_connections_make_the_same_file() = runBlocking {
        val dir = tmp.newFolder()
        val out = withTimeout(60_000) { transfer().run(item(dir)) }
        val done = (out as Transfer.Outcome.Done).item
        assertEquals("sintel-trailer.bin", done.fileName)
        assertEquals(data.size.toLong(), done.size)
        assertArrayEquals(data, File(dir, done.fileName).readBytes())
        assertTrue(done.resumable)
        val asked = requests.mapNotNull { it.headers["Range"] }.toSet()
        assertTrue("several parts asked: $asked", asked.size >= 4)
        assertTrue(requests.all { it.headers["Accept-Encoding"] == "identity" })
    }

    @Test
    fun a_stopped_download_resumes_where_it_was() = runBlocking {
        val dir = tmp.newFolder()
        slow = true
        val saved = mutableListOf<DownloadEntity>()
        val job = launch(Dispatchers.IO) { transfer(saved).run(item(dir)) }
        // Long enough for some parts to arrive and the progress to be saved (every 3 s).
        delay(4_000)
        job.cancel()
        job.join()
        val last = synchronized(saved) { saved.last() }
        assertTrue("some saved: ${last.done}", last.done in 1 until data.size)
        slow = false
        requests.clear()
        val out = withTimeout(60_000) { transfer().run(last) }
        val done = (out as Transfer.Outcome.Done).item
        assertArrayEquals(data, File(dir, done.fileName).readBytes())
        // Only what was missing was asked for, each part only while the file is the same one.
        assertTrue(requests.none { it.headers["Range"] == "bytes=0-" })
        assertTrue(requests.all { it.headers["If-Range"] == "\"v1\"" })
    }

    @Test
    fun a_file_that_changed_on_the_server_starts_again() = runBlocking {
        val dir = tmp.newFolder()
        slow = true
        val saved = mutableListOf<DownloadEntity>()
        val job = launch(Dispatchers.IO) { transfer(saved).run(item(dir)) }
        delay(4_000)
        job.cancel()
        job.join()
        slow = false
        etag = "\"v2\""
        val out = withTimeout(60_000) { transfer().run(synchronized(saved) { saved.last() }) }
        val failed = out as Transfer.Outcome.Failed
        assertEquals(Problem.CHANGED, failed.problem)
        assertEquals(0L, failed.item.done)
    }

    @Test
    fun a_server_without_ranges_gives_the_file_in_one_connection() = runBlocking {
        val dir = tmp.newFolder()
        ranges = false
        val done = (withTimeout(60_000) { transfer().run(item(dir)) } as Transfer.Outcome.Done).item
        assertArrayEquals(data, File(dir, done.fileName).readBytes())
        assertEquals(false, done.resumable)
        assertEquals(1, requests.size)
    }

    @Test
    fun no_room_is_said_before_anything_is_written() = runBlocking {
        val dir = tmp.newFolder()
        room = 1024
        val out = withTimeout(30_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.DISK_FULL, out.problem)
        // Nothing half-written was left as if it were the file.
        assertTrue(!File(dir, "sintel-trailer.bin").exists())
    }

    @Test
    fun a_folder_that_cannot_hold_the_size_is_said() = runBlocking {
        val dir = tmp.newFolder()
        tooBig = true
        val out = withTimeout(30_000) { transfer().run(item(dir)) } as Transfer.Outcome.Failed
        assertEquals(Problem.TOO_BIG, out.problem)
    }

    @Test
    fun a_missing_file_is_said() = runBlocking {
        val dir = tmp.newFolder()
        val bad = item(dir).copy(url = server.url("/files/none.bin").toString())
        val out = withTimeout(30_000) { transfer().run(bad) }
        assertEquals(Problem.ofStatus(404), (out as Transfer.Outcome.Failed).problem)
    }
}
