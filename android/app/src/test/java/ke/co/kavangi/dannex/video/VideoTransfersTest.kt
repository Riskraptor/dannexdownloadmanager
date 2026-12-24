package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.downloads.FakeFiles
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.SpeedLimiter
import ke.co.kavangi.dannex.downloads.Transfer
import ke.co.kavangi.dannex.downloads.TransferKit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import javax.crypto.Cipher
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Videos saved from a server of this test's own (127.0.0.1) with media made here: picture and
 * sound apart, streams in pieces, scrambled ones, parts, broadcasts; stopped, refused and taken
 * up again.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class VideoTransfersTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val server = MockWebServer()
    private val served = ConcurrentHashMap<String, () -> ByteArray>()
    private val requests = ConcurrentLinkedQueue<RecordedRequest>()

    /** Paths the site answers with a status only. */
    private val refused = ConcurrentHashMap<String, Int>()

    /** Milliseconds every answer takes. */
    @Volatile
    private var wait = 0L

    private val files = FakeFiles()
    private lateinit var works: Works
    private lateinit var out: File
    private val lives = ConcurrentLinkedQueue<Live>()
    private val saved = ConcurrentLinkedQueue<DownloadEntity>()

    @Before
    fun up() {
        works = Works(File(tmp.root, "works"))
        out = tmp.newFolder("out")
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requests += request
                if (wait > 0) Thread.sleep(wait)
                val path = request.url.encodedPath
                refused[path]?.let { return MockResponse.Builder().code(it).build() }
                val data = served[path]?.invoke() ?: return MockResponse.Builder().code(404).build()
                val range = request.headers["Range"]?.removePrefix("bytes=")
                val b = MockResponse.Builder().addHeader("Content-Type", "application/octet-stream").addHeader("ETag", "\"1\"")
                if (range == null) return b.code(200).body(Buffer().write(data)).build()
                val from = range.substringBefore('-').toLong()
                val to = minOf(range.substringAfter('-').toLongOrNull() ?: Long.MAX_VALUE, data.size - 1L)
                if (from > to) return MockResponse.Builder().code(416).build()
                return b.code(206).addHeader("Content-Range", "bytes $from-$to/${data.size}").body(Buffer().write(data, from.toInt(), (to - from + 1).toInt())).build()
            }
        }
        server.start()
    }

    @After
    fun down() = server.close()

    private fun at(path: String) = server.url(path).toString()

    private fun serve(path: String, data: ByteArray): String {
        served[path] = { data }
        return at(path)
    }

    private fun kit(connections: Int = 4) = TransferKit(
        http = OkHttpClient(), limiter = SpeedLimiter(), storage = files, userAgent = "DDM test", connections = connections, minFree = 0, inUse = { emptySet() },
        report = { lives += it }, persist = { saved += it }, moves = { 0 }, allowed = { true },
    )

    private fun row(wanted: Wanted, name: String = "A walk.mp4") =
        DownloadEntity(id = 7, url = "https://site.example/v#ddm-v720mp4", page = "https://site.example/v", fileName = name, dir = out.path, media = wanted.encode())

    private fun run(wanted: Wanted, kit: TransferKit = kit(), name: String = "A walk.mp4", look: suspend () -> Plan): Transfer.Outcome = runBlocking(Dispatchers.Default) {
        withTimeout(60_000) { VideoTransfers(works, { _, _, _ -> look() }).run(row(wanted, name), kit) }
    }

    private fun done(o: Transfer.Outcome): DownloadEntity {
        assertTrue((o as? Transfer.Outcome.Failed)?.problem.toString(), o is Transfer.Outcome.Done)
        return (o as Transfer.Outcome.Done).item
    }

    private fun problem(o: Transfer.Outcome) = (o as Transfer.Outcome.Failed).problem

    private fun apart(): Plan {
        val p = MadeMedia.mp4(tmp.newFile(), MadeMedia.h264() to MadeMedia.pictures(250)).readBytes()
        val s = MadeMedia.mp4(tmp.newFile(), MadeMedia.aac to MadeMedia.sounds(MadeMedia.soundsFor(10))).readBytes()
        return Plan(
            listOf(
                Source(Source.FILE, serve("/p.mp4", p), role = Source.PICTURE, id = "136", size = p.size.toLong(), about = false, lines = 240),
                Source(Source.FILE, serve("/s.m4a", s), role = Source.SOUND, id = "140", size = s.size.toLong(), about = false),
            ),
            "mp4", title = "A walk", seconds = 10.0,
        )
    }

    @Test
    fun picture_and_sound_become_one_file() {
        val plan = apart()
        val d = done(run(Wanted(lines = 240)) { plan })
        assertEquals("A walk.mp4", d.fileName)
        assertEquals("https://site.example/v#ddm-v720mp4", d.url)
        val f = File(out, "A walk.mp4")
        assertEquals(f.length(), d.size)
        assertEquals("video/mp4", d.mime)
        val seen = MadeMedia.seen(f)
        assertEquals(250, seen.pictures.size)
        assertEquals(MadeMedia.soundsFor(10), seen.sounds.size)
        assertEquals(10, seen.pictures.count { it.key })
        assertEquals(0L, seen.pictures.first().timeUs)
        assertEquals(249 * MadeMedia.FRAME_US, seen.pictures.last().timeUs)
        assertEquals(44_100, seen.sound?.sampleRate)
        // One row's progress: the sum of both, then the joining said; nothing is left of the work.
        assertEquals(plan.size, saved.last().done)
        assertEquals(plan.size, saved.last().size)
        assertTrue(lives.any { it.step == Live.Step.JOINING })
        assertFalse(works.has(7))
        assertEquals(listOf("A walk.mp4"), out.list()!!.toList())
    }

    @Test
    fun addresses_that_ran_out_are_looked_up_once_more() {
        val plan = apart()
        refused["/old.m4a"] = 403
        var looks = 0
        val d = done(
            run(Wanted(lines = 240)) {
                if (looks++ == 0) plan.copy(sources = listOf(plan.sources[0], plan.sources[1].copy(url = at("/old.m4a")))) else plan
            },
        )
        assertEquals(2, looks)
        assertEquals(250, MadeMedia.seen(File(out, d.fileName)).pictures.size)
        assertTrue(lives.any { it.step == Live.Step.LOOKING })
    }

    @Test
    fun a_site_that_goes_on_refusing_is_told() {
        refused["/x.mp4"] = 403
        var looks = 0
        val o = run(Wanted()) {
            looks++
            Plan(listOf(Source(Source.FILE, at("/x.mp4"), role = Source.BOTH)), "mp4", whole = true)
        }
        assertEquals(Problem.DENIED, problem(o))
        assertEquals(2, looks)
    }

    private fun stream(pieces: List<ByteArray>, ms: Int, name: String = "v", extra: (Int) -> String = { "" }, head: String = ""): String {
        pieces.forEachIndexed { i, b -> serve("/$name/$i.ts", b) }
        val text = buildString {
            append("#EXTM3U\n#EXT-X-TARGETDURATION:${ms / 1000 + 1}\n$head")
            pieces.indices.forEach { i -> append(extra(i)).append("#EXTINF:${ms / 1000.0},\n$i.ts\n") }
            append("#EXT-X-ENDLIST\n")
        }
        return serve("/$name/list.m3u8", text.toByteArray())
    }

    private fun one(url: String, seconds: Double = 12.0) = Plan(listOf(Source(Source.LIST, url, id = "hls")), "mp4", title = "A walk", seconds = seconds)

    @Test
    fun a_stream_becomes_an_mp4() {
        for (delimited in listOf(true, false)) {
            val url = stream(MadeMedia.tsPieces(12, 2, delimited), 2_000)
            val seen = MadeMedia.seen(File(out, done(run(Wanted()) { one(url) }).fileName))
            assertEquals("delimited $delimited", 300, seen.pictures.size)
            assertEquals(MadeMedia.soundsFor(12), seen.sounds.size)
            assertEquals(299 * MadeMedia.FRAME_US, seen.pictures.last().timeUs)
            assertEquals(320, seen.picture?.width)
            File(out, "A walk.mp4").delete()
        }
    }

    @Test
    fun scrambled_pieces_with_an_open_key() {
        val key = ByteArray(16) { (it * 7 + 1).toByte() }
        fun hidden(b: ByteArray, iv: ByteArray) = Cipher.getInstance("AES/CBC/PKCS5Padding").run {
            init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), IvParameterSpec(iv))
            doFinal(b)
        }
        val pieces = MadeMedia.tsPieces(6, 2).mapIndexed { i, b -> hidden(b, ByteArray(16).also { it[15] = i.toByte() }) }
        serve("/k/key.bin", key)
        val url = stream(pieces, 2_000, "k", head = "#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n")
        assertEquals(150, MadeMedia.seen(File(out, done(run(Wanted()) { one(url, 6.0) }).fileName)).pictures.size)
        assertEquals(1, requests.count { it.url.encodedPath == "/k/key.bin" })
    }

    @Test
    fun a_protected_stream_is_never_tried() {
        val url = stream(MadeMedia.tsPieces(2, 2), 2_000, "drm", head = "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n")
        assertEquals(Problem.PROTECTED, problem(run(Wanted()) { one(url) }))
        assertEquals(1, requests.size)
    }

    @Test
    fun stopped_in_the_middle_only_the_rest_is_fetched() {
        val url = stream(MadeMedia.tsPieces(20, 2), 2_000)
        wait = 150
        val t = VideoTransfers(works, { _, _, _ -> one(url, 20.0) })
        runBlocking(Dispatchers.Default) {
            val first = launch { t.run(row(Wanted()), kit(2)) }
            withTimeout(20_000) { while (requests.count { it.url.encodedPath.endsWith(".ts") } < 6) delay(20) }
            first.cancelAndJoin()
        }
        val pieces = requests.count { it.url.encodedPath.endsWith(".ts") }
        assertTrue("$pieces", pieces < 10)
        assertTrue(works.has(7))
        // The row as it was kept: its progress is the pieces'.
        assertTrue(saved.last().done > 0)
        wait = 0
        requests.clear()
        val d = done(runBlocking(Dispatchers.Default) { VideoTransfers(works, { _, _, _ -> error("not looked up again") }).run(saved.last(), kit()) })
        assertTrue(requests.count { it.url.encodedPath.endsWith(".ts") } <= 10 - (pieces - 2))
        assertEquals(500, MadeMedia.seen(File(out, d.fileName)).pictures.size)
    }

    @Test
    fun an_advertisement_of_another_shape_is_left_out() {
        // Two seconds of 160 wide with only a picture, then the video itself.
        val ad = MadeMedia.ts(MadeMedia.pictures(50, 25, true, inBand = true, width = 160), emptyList(), startUs = 5_000_000)
        val url = stream(listOf(ad) + MadeMedia.tsPieces(8, 2, startUs = 90_000_000), 2_000, extra = { if (it == 1) "#EXT-X-DISCONTINUITY\n" else "" })
        val seen = MadeMedia.seen(File(out, done(run(Wanted()) { one(url, 10.0) }).fileName))
        assertEquals(200, seen.pictures.size)
        assertEquals(0L, seen.pictures.first().timeUs)
    }

    @Test
    fun a_break_is_closed_up() {
        val url = stream(MadeMedia.tsPieces(4, 2, startUs = 1_000_000) + MadeMedia.tsPieces(4, 2, startUs = 900_000_000), 2_000, extra = { if (it == 2) "#EXT-X-DISCONTINUITY\n" else "" })
        val seen = MadeMedia.seen(File(out, done(run(Wanted()) { one(url, 8.0) }).fileName))
        assertEquals(200, seen.pictures.size)
        // Eight seconds on one clock, no gap of fifteen minutes.
        assertTrue("${seen.pictures.last().timeUs}", seen.pictures.last().timeUs in 7_800_000L..8_200_000L)
    }

    @Test
    fun a_part_of_a_stream() {
        val url = stream(MadeMedia.tsPieces(20, 2), 2_000)
        val d = done(run(Wanted(from = 7_000, to = 11_000)) { one(url, 20.0) })
        // From 4 s on (a piece more than needed) to 12 s: four pieces of ten.
        assertEquals(setOf("/v/2.ts", "/v/3.ts", "/v/4.ts", "/v/5.ts"), requests.map { it.url.encodedPath }.filter { it.endsWith(".ts") }.toSet())
        val seen = MadeMedia.seen(File(out, d.fileName))
        val shown = seen.pictures.filter { it.timeUs >= 0 }
        assertEquals(100, shown.size)
        assertTrue("${seen.sounds.first().timeUs}", seen.sounds.first().timeUs in -30_000L..30_000L)
        assertTrue("${seen.sounds.last().timeUs}", seen.sounds.last().timeUs in 3_900_000L..4_000_000L)
    }

    @Test
    fun a_part_of_a_long_file_takes_only_its_bytes() {
        val whole = MadeMedia.mp4(tmp.newFile(), MadeMedia.h264() to MadeMedia.pictures(25 * 300), MadeMedia.aac to MadeMedia.sounds(MadeMedia.soundsFor(300))).readBytes()
        val url = serve("/long.mp4", whole)
        val d = done(run(Wanted(from = 100_000, to = 104_000)) { Plan(listOf(Source(Source.FILE, url, size = whole.size.toLong(), about = false)), "mp4", seconds = 300.0) })
        val seen = MadeMedia.seen(File(out, d.fileName))
        assertEquals(100, seen.pictures.count { it.timeUs >= 0 })
        assertTrue(seen.pictures.first().key)
    }

    @Test
    fun a_file_saved_as_it_is() {
        val b = ByteArray(700_000) { (it * 31).toByte() }
        val url = serve("/m.mp4", b)
        val d = done(run(Wanted(), name = "Clip.mp4") { Plan(listOf(Source(Source.FILE, url, headers = mapOf("Referer" to "https://site.example/", "X-A" to "1"))), "mp4", whole = true) })
        assertTrue(b.contentEquals(File(out, "Clip.mp4").readBytes()))
        assertEquals("https://site.example/v#ddm-v720mp4", d.url)
        assertEquals("https://site.example/v", d.page)
        assertEquals("https://site.example/", requests.first().headers["Referer"])
        assertEquals("1", requests.first().headers["X-A"])
    }

    @Test
    fun fragments_with_their_sound_apart() {
        val (pi, pp) = MadeMedia.fragments(MadeMedia.h264() to MadeMedia.pictures(200), 2_000)
        val (si, sp) = MadeMedia.fragments(MadeMedia.aac to MadeMedia.sounds(MadeMedia.soundsFor(8)), 2_000)
        assertTrue("${pp.size}", pp.size >= 3)
        fun list(name: String, init: ByteArray, all: List<ByteArray>) = PieceList(
            all.mapIndexed { i, b -> Piece(serve("/$name/$i.m4s", b), ms = 2_000, start = 0, n = i.toLong()) }, listOf(Piece(serve("/$name/init.mp4", init))),
        )
        val plan = Plan(listOf(Source(Source.PIECES, at("/p"), role = Source.PICTURE, list = list("fp", pi, pp)), Source(Source.PIECES, at("/s"), role = Source.SOUND, list = list("fs", si, sp))), "mp4", seconds = 8.0)
        val seen = MadeMedia.seen(File(out, done(run(Wanted()) { plan }).fileName))
        assertEquals(200, seen.pictures.size)
        assertEquals(MadeMedia.soundsFor(8), seen.sounds.size)
    }

    @Test
    fun vp9_and_opus_become_a_webm() {
        val frames = MadeMedia.pictures(100).map { MadeMedia.Frame(it.timeUs, it.key, byteArrayOf(if (it.key) 0x82.toByte() else 0x86.toByte(), 0x49, 0x83.toByte(), 0x42, 0, 0x13, 0xf0.toByte(), 0x0e, 0xf6.toByte()) + it.data.copyOfRange(8, 100)) }
        val moments = List(200) { MadeMedia.Frame(it * 20_000L, true, byteArrayOf(0xfc.toByte()) + ByteArray(90) { b -> (b + 1).toByte() }) }
        val s = serve("/s.webm", MadeMedia.webm(tmp.newFile(), MadeMedia.opus to moments).readBytes())
        // The picture in a WebM of its own, and in an MP4 that names no language.
        val own = MadeMedia.vp9.buildUpon().setLanguage("en").build()
        for (p in listOf(MadeMedia.webm(tmp.newFile(), own to frames), MadeMedia.mp4(tmp.newFile(), MadeMedia.vp9 to frames))) {
            val plan = Plan(listOf(Source(Source.FILE, serve("/${p.name}", p.readBytes()), role = Source.PICTURE), Source(Source.FILE, s, role = Source.SOUND)), "webm", seconds = 4.0)
            val d = done(run(Wanted(ext = "webm")) { plan })
            assertEquals("A walk.webm", d.fileName)
            val f = File(out, d.fileName)
            val seen = MadeMedia.seen(f)
            assertEquals(100, seen.pictures.size)
            assertEquals(200, seen.sounds.size)
            f.delete()
        }
    }

    @Test
    fun only_the_sound_of_a_stream() {
        val url = stream(MadeMedia.tsPieces(4, 2), 2_000)
        val d = done(run(Wanted(kind = Wanted.SOUND, ext = "m4a"), name = "Song.m4a") { one(url, 4.0).copy(ext = "m4a") })
        assertEquals("Song.m4a", d.fileName)
        val seen = MadeMedia.seen(File(out, "Song.m4a"))
        assertTrue(seen.pictures.isEmpty())
        assertEquals(MadeMedia.soundsFor(4), seen.sounds.size)
    }

    @Test
    fun a_broadcast_recorded_until_it_is_stopped() {
        val pieces = MadeMedia.tsPieces(40, 2)
        pieces.forEachIndexed { i, b -> serve("/live/$i.ts", b) }
        val began = System.nanoTime()
        // A new piece every half second: a broadcast at four times its speed.
        served["/live/list.m3u8"] = {
            val now = ((System.nanoTime() - began) / 500_000_000L).toInt().coerceIn(0, 14)
            ("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:$now\n" + (now until now + 5).joinToString("") { "#EXTINF:2.0,\n$it.ts\n" }).toByteArray()
        }
        val t = VideoTransfers(works, { _, _, _ -> one(at("/live/list.m3u8"), 0.0).copy(live = true) })
        val o = runBlocking(Dispatchers.Default) {
            var got: Transfer.Outcome? = null
            val job = launch { got = t.run(row(Wanted(live = true)), kit()) }
            withTimeout(30_000) { while (lives.none { it.step == Live.Step.RECORDING && it.recorded >= 12_000 }) delay(50) }
            assertTrue(t.finish(7))
            assertFalse(t.finish(8))
            withTimeout(30_000) { job.join() }
            got!!
        }
        val seen = MadeMedia.seen(File(out, done(o).fileName))
        assertTrue("${seen.pictures.size}", seen.pictures.size >= 300)
        assertEquals(0L, seen.pictures.first().timeUs)
        // What was asked to end stays ended, whatever happens while it is put together.
        assertTrue(saved.any { Wanted.of(it.media)?.stopped == true })
    }

    @Test
    fun a_recording_goes_on_from_its_first_hole() {
        fun live(from: Int, n: Int) = PieceList(List(n) { Piece("https://live.example/${from + it}.ts", ms = 2_000, n = from.toLong() + it) }, live = true)
        val work = works.of(7)
        work.keepList(0, live(100, 6))
        // Ended in the middle of a turn: the fourth never came, the fifth did; the second was gone from the site.
        for (n in listOf(0, 2, 4)) File(work.pieces(0), "000000$n").writeText("piece $n")
        File(work.pieces(0), "0000001.gone").createNewFile()
        val s = Stream(0, Source(Source.LIST, "https://live.example/list.m3u8"), Asking("DDM test", emptyMap(), null, null, "https://live.example/list.m3u8"), work, Wanted(live = true), kit())
        assertEquals(6_000L, s.recordedMs())
        assertEquals(listOf(100L, 101, 102), s.recorded!!.pieces.map { it.n })
        assertFalse(File(work.pieces(0), "0000004").exists())
        val now = live(102, 5)
        assertFalse(Growing.gap(s.recorded, now))
        assertEquals((100L..106).toList(), Growing.with(s.recorded, now, false).pieces.map { it.n })
    }

    @Test
    fun a_broadcast_that_ends_is_kept() {
        val pieces = MadeMedia.tsPieces(8, 2)
        pieces.forEachIndexed { i, b -> serve("/end/$i.ts", b) }
        var asked = 0
        served["/end/list.m3u8"] = {
            val over = asked++ >= 2
            ("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n" + (0 until if (over) 4 else 3).joinToString("") { "#EXTINF:2.0,\n$it.ts\n" } + if (over) "#EXT-X-ENDLIST\n" else "").toByteArray()
        }
        val d = done(run(Wanted(live = true)) { one(at("/end/list.m3u8"), 0.0).copy(live = true) })
        assertEquals(200, MadeMedia.seen(File(out, d.fileName)).pictures.size)
    }

    @Test
    fun subtitles_beside_the_video() {
        val plan = apart()
        val vtt = serve("/en.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nhello\n".toByteArray())
        val d = done(
            run(Wanted(subtitles = listOf("en", "de"))) {
                plan.copy(subtitles = listOf(SubtitleSource("en", "en", "vtt", vtt), SubtitleSource("de", "de", "vtt", at("/gone.vtt"))))
            },
        )
        // One that can't be had doesn't hold the video back.
        assertEquals(setOf("A walk.mp4", "A walk.en.srt"), out.list()!!.toSet())
        assertEquals("1\r\n00:00:01,000 --> 00:00:02,000\r\nhello\r\n\r\n", File(out, "A walk.en.srt").readText())
        assertEquals("A walk.mp4", d.fileName)
    }

    @Test
    fun a_full_phone_is_told_before_the_work_is_lost() {
        val plan = apart()
        files.room = 1_000
        assertEquals(Problem.DISK_FULL, problem(run(Wanted()) { plan }))
        // What came is still there: with room again, nothing is fetched twice.
        files.room = null
        requests.clear()
        done(run(Wanted()) { error("not looked up again") })
        assertEquals(0, requests.size)
    }

    @Test
    fun why_a_look_failed_is_the_rows_reason() {
        fun told(w: Why) = problem(run(Wanted()) { throw LookFailed(w) })
        assertEquals(Problem.SIGN_IN, told(Why.SIGN_IN))
        assertEquals(Problem.SITE_BUSY, told(Why.BLOCKED))
        assertEquals(Problem.NO_VIDEO, told(Why.GONE))
        assertEquals(Problem.NETWORK, told(Why.NETWORK))
        assertEquals(Problem.PROTECTED, told(Why.PROTECTED))
    }
}
