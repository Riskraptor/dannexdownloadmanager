package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.downloads.Added
import kotlinx.coroutines.runBlocking
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.ByteArrayOutputStream
import java.io.File
import java.math.BigInteger
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.Signature
import java.security.interfaces.RSAPublicKey
import java.util.Locale
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** Looks, the usual choice, what is remembered, what a row is made of; and the reader's own updates. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class VideoDeskTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val server = MockWebServer()

    @After
    fun down() = server.close()

    private fun page(name: String) = javaClass.getResource("/video/$name.json")!!.readText()

    private class Fake(var answer: (PageRef) -> PageAnswer) : Looker {
        val asked = mutableListOf<PageRef>()
        override suspend fun look(page: PageRef, media: PageMedia?, from: Int, to: Int): PageAnswer {
            asked += page
            return answer(page)
        }
    }

    /** What the engine was run with, and what it said. */
    private val ran = mutableListOf<List<String>>()
    private var says: (List<String>) -> Ran = { Ran(0, "2026.12.12\n".toByteArray(), "") }

    private fun home(included: Boolean = true, sdk: Int = 34): ToolHome {
        val native = tmp.newFolder()
        File(native, Tools.ENGINE).writeText("x")
        File(native, Tools.ENGINE_FILES).writeBytes(zip("usr/lib/libssl.so.3" to "x"))
        val shared = mapOf(
            Tools.ENGINE_SHARED to zip("usr/lib/python3.12/os.py" to "pass"),
            Tools.READER to "#!/usr/bin/env python3\n".toByteArray() + zip("__main__.py" to "pass"),
        )
        return ToolHome(native, File(tmp.newFolder(), "tools"), File(tmp.newFolder(), "cache"), "e1", "2026.12.12", sdk, included) { shared.getValue(it).inputStream() }
    }

    private fun tools(home: ToolHome = home()) = Tools(home) { command, _, _, _, _ ->
        ran += command
        says(command)
    }

    private fun zip(vararg files: Pair<String, String>): ByteArray {
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { z ->
            for ((name, text) in files) {
                z.putNextEntry(ZipEntry(name))
                z.write(text.toByteArray())
                z.closeEntry()
            }
        }
        return out.toByteArray()
    }

    private val added = mutableListOf<NewVideo>()
    private val memory by lazy { File(tmp.newFolder(), "last.json") }

    private fun desk(looker: Looker, quality: VideoQuality = VideoQuality.ASK, renewed: suspend () -> Boolean = { false }) = VideoDesk(
        looker, tools(), Remembered(memory), { quality }, { _, _, _, _ -> true }, { Locale.ENGLISH },
        { v ->
            added += v
            Added.New(added.size.toLong())
        },
        renewed = renewed,
    )

    private val watch = PageRef("https://www.youtube.com/watch?v=talkABC", cookies = "SID=1")

    @Test
    fun one_tap_takes_the_usual_and_the_next_time_the_last() = runBlocking {
        val d = desk(Fake { p -> PageReading.read(page("youtube"), p.url)!! })
        val v = d.look(watch) as Looked.Video
        val usual = d.usual(v.video, v.offer)!!
        assertEquals(1080, usual.lines)
        val small = v.offer.videos.first { it.lines == 480 }
        assertTrue(d.save(watch, v.video, small, Planner.wanted(v.video, small)) is Added.New)
        assertEquals(480, d.usual(v.video, v.offer)?.lines)
        val n = added.single()
        assertEquals("A Talk.mp4", n.name)
        assertEquals("https://www.youtube.com/watch?v=talkABC#ddm-v480mp4", n.url)
        // The person didn't say their sign-in goes along: it doesn't.
        assertNull(n.page.cookies)
        // The plan made with it is taken once, by its download.
        assertEquals(listOf("135", "140"), d.take(n.url)?.sources?.map { it.id })
        assertNull(d.take(n.url))
        // A private tab's choice isn't remembered.
        val song = v.offer.sounds[0]
        d.save(watch.copy(privately = true), v.video, song, Planner.wanted(v.video, song))
        assertEquals(480, d.usual(v.video, v.offer)?.lines)
    }

    @Test
    fun settings_quality_is_the_first_usual() = runBlocking {
        fun usual(q: VideoQuality) = runBlocking {
            val d = desk(Fake { p -> PageReading.read(page("youtube"), p.url)!! }, q)
            (d.look(watch) as Looked.Video).let { d.usual(it.video, it.offer) }!!
        }
        assertEquals(720, usual(VideoQuality.Q720).lines)
        assertEquals("m4a", usual(VideoQuality.MP3).ext)
        assertEquals(1080, usual(VideoQuality.BEST).lines)
    }

    @Test
    fun a_look_again_finds_the_same_choice() = runBlocking {
        val d = desk(Fake { p -> PageReading.read(page("youtube"), p.url)!! })
        val plan = d.plan(watch, Wanted(lines = 720, main = "136", sound = "140", ext = "mp4"), watch.url)
        assertEquals(listOf("136", "140"), plan.sources.map { it.id })
        // Its stream isn't there any more: the same quality in another kind.
        assertEquals(listOf("136", "140"), d.plan(watch, Wanted(lines = 720, main = "999"), watch.url).sources.map { it.id })
        assertEquals(listOf("251"), d.plan(watch, Wanted(Wanted.SOUND, ext = "opus"), watch.url).sources.map { it.id })
    }

    @Test
    fun a_newer_reader_gets_one_more_look() = runBlocking {
        var n = 0
        val looker = Fake { p -> if (n++ == 0) throw LookFailed(Why.OTHER, "x") else PageReading.read(page("youtube"), p.url)!! }
        assertTrue(desk(looker, renewed = { true }).look(watch) is Looked.Video)
        n = 0
        assertEquals(Why.OTHER, (desk(looker).look(watch) as Looked.Failed).why)
        // Only for a page it couldn't make out, not for one it understood well.
        val told = Fake { throw LookFailed(Why.SIGN_IN) }
        assertEquals(Why.SIGN_IN, (desk(told, renewed = { error("not asked") }).look(watch) as Looked.Failed).why)
    }

    @Test
    fun lists_go_on_and_their_rows_are_looked_up_later() = runBlocking {
        val entries = (1..100).joinToString(",") { """{"_type":"url","ie_key":"Youtube","url":"https://www.youtube.com/watch?v=v$it","title":"Part $it"}""" }
        val d = desk(Fake { p -> PageReading.read("""{"_type":"playlist","title":"All","extractor_key":"YoutubeTab","playlist_count":250,"entries":[$entries]}""", p.url)!! })
        val l = d.look(PageRef("https://www.youtube.com/playlist?list=PL1")) as Looked.Many
        assertTrue(l.more)
        assertTrue((d.look(PageRef("https://www.youtube.com/playlist?list=PL1"), from = 201) as Looked.Many).let { !it.more })
        d.save(watch, l.list.entries[0], LastChoice(Wanted.VIDEO, 720), number = 3)
        assertEquals("03 Part 1.mp4", added.last().name)
        assertEquals("https://www.youtube.com/watch?v=v1", added.last().page.url)
        assertNull(d.take(added.last().url))
    }

    @Test
    fun what_this_phone_cant_look_at() {
        val none = Fake { error("") }
        fun desk(t: Tools) = VideoDesk(none, t, Remembered(memory), { VideoQuality.ASK }, { _, _, _, _ -> true }, { Locale.ENGLISH }, { Added.New(1) })
        assertTrue(desk(tools()).canLook("https://a.example/page"))
        assertFalse(desk(tools()).canLook("magnet:?xt=urn:btih:1"))
        val old = desk(tools(home(sdk = 23)))
        assertEquals(Tools.Able.OLD_ANDROID, old.able)
        assertFalse(old.canLook("https://a.example/page"))
        // A stream's own list needs no reader.
        assertTrue(old.canLook("https://a.example/live.m3u8?x=1"))
        assertEquals(Tools.Able.NOT_INCLUDED, desk(tools(home(included = false))).able)
    }

    @Test
    fun the_page_reader_is_unpacked_once_and_its_cookies_go() = runBlocking {
        val t = tools()
        val jars = mutableListOf<String>()
        says = { c ->
            c.getOrNull(c.indexOf("--cookies") + 1)?.takeIf { "--cookies" in c }?.let { jars += File(it).readText() }
            Ran(0, page("youtube").toByteArray(), "WARNING: nothing")
        }
        val looker = PhoneLooker(t, OkHttpClient()) { "UA" }
        assertTrue(looker.look(watch) is PageAnswer.One)
        assertTrue(t.isReady)
        assertTrue("SID\t1" in jars.single())
        assertEquals(0, t.home.cache.listFiles().orEmpty().count { it.name.startsWith("c-") })
        assertTrue(ran.single()[0].endsWith(Tools.ENGINE))
        assertTrue(ran.single().contains("https://www.youtube.com/watch?v=talkABC"))
        looker.look(watch.copy(cookies = null))
        assertEquals(2, ran.size)
        assertFalse("--cookies" in ran[1])
    }

    @Test
    fun the_engine_is_put_together_from_its_own_files_and_those_of_every_processor() = runBlocking {
        val t = tools()
        t.ready()
        val usr = File(t.home.root, "engine-e1/usr/lib")
        assertEquals("x", File(usr, "libssl.so.3").readText())
        assertEquals("pass", File(usr, "python3.12/os.py").readText())
        assertNull(t.unpacking.value)
    }

    @Test
    fun cookies_left_by_a_look_that_never_ended_go_at_the_next_start() = runBlocking {
        val home = home()
        // The app was ended in the middle of a look.
        val left = tools(home).cookies.lend("SID")
        val other = File(home.cache, "reader").apply { mkdirs() }
        assertTrue(left.exists())
        // Its next start, with a look under way already.
        val t = tools(home)
        val now = t.cookies.lend("SID2")
        t.cookies.clear()
        assertFalse(left.exists())
        assertTrue(now.exists())
        assertTrue(other.exists())
        t.cookies.back(now)
        assertEquals(listOf("reader"), home.cache.list()!!.toList())
    }

    @Test
    fun a_look_that_fails_or_is_stopped_leaves_no_cookies() = runBlocking {
        val t = tools()
        says = { Ran(1, ByteArray(0), "ERROR: boom") }
        assertThrows(LookFailed::class.java) { runBlocking { PhoneLooker(t, OkHttpClient()) { "UA" }.look(watch) } }
        assertEquals(1, ran.size)
        says = { throw kotlinx.coroutines.CancellationException("closed") }
        assertThrows(kotlinx.coroutines.CancellationException::class.java) { runBlocking { PhoneLooker(t, OkHttpClient()) { "UA" }.look(watch) } }
        assertEquals(0, t.home.cache.listFiles().orEmpty().count { it.name.startsWith("c-") })
    }

    @Test
    fun signed_in_without_streams_is_looked_at_as_anybody() = runBlocking {
        says = { c -> if ("--cookies" in c) Ran(1, ByteArray(0), "ERROR: [youtube] a: Requested format is not available. Use --list-formats") else Ran(0, page("youtube").toByteArray(), "") }
        assertTrue(PhoneLooker(tools(), OkHttpClient()) { "UA" }.look(watch) is PageAnswer.One)
        assertEquals(2, ran.size)
    }

    // ---- the reader's own updates ---------------------------------------------------------------

    private fun mpi(n: BigInteger): ByteArray = n.toByteArray().let { if (it[0].toInt() == 0) it.drop(1).toByteArray() else it }.let { byteArrayOf((n.bitLength() shr 8).toByte(), n.bitLength().toByte()) + it }

    private fun packet(tag: Int, body: ByteArray) = byteArrayOf((0xc0 or tag).toByte(), 0xff.toByte()) + int(body.size) + body
    private fun int(n: Int) = byteArrayOf((n shr 24).toByte(), (n shr 16).toByte(), (n shr 8).toByte(), n.toByte())

    private fun keyBody(k: KeyPair) = (k.public as RSAPublicKey).let { byteArrayOf(4, 0, 0, 0, 1, 1) + mpi(it.modulus) + mpi(it.publicExponent) }

    /** [data] signed as a release's maker does it. */
    private fun signed(k: KeyPair, data: ByteArray): ByteArray {
        val body = keyBody(k)
        val print = MessageDigest.getInstance("SHA-1").digest(byteArrayOf(0x99.toByte(), (body.size shr 8).toByte(), body.size.toByte()) + body)
        val hashed = byteArrayOf(5, 2, 0, 0, 0, 2)
        val head = byteArrayOf(4, 0, 1, 10, 0, hashed.size.toByte()) + hashed
        val all = data + head + byteArrayOf(4, 0xff.toByte()) + int(head.size)
        val value = Signature.getInstance("SHA512withRSA").run {
            initSign(k.private)
            update(all)
            sign()
        }
        val left = MessageDigest.getInstance("SHA-512").digest(all).copyOf(2)
        return packet(2, head + byteArrayOf(0, 10, 9, 16) + print.takeLast(8).toByteArray() + left + mpi(BigInteger(1, value)))
    }

    private class Release(var sums: ByteArray, var sig: ByteArray, var file: ByteArray, var tag: String = "2026.12.20")

    private fun updates(t: Tools, r: Release, k: KeyPair): ToolUpdates {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.url.encodedPath
                fun ok(b: ByteArray) = MockResponse.Builder().code(200).body(Buffer().write(b)).build()
                return when {
                    path == "/releases/latest" -> MockResponse.Builder().code(302).addHeader("Location", "/releases/tag/${r.tag}").build()
                    path.startsWith("/releases/tag/") -> ok(ByteArray(0))
                    path.endsWith("/SHA2-256SUMS") -> ok(r.sums)
                    path.endsWith("/SHA2-256SUMS.sig") -> ok(r.sig)
                    path.endsWith("/yt-dlp") -> ok(r.file)
                    else -> MockResponse.Builder().code(404).build()
                }
            }
        }
        server.start()
        return ToolUpdates(t, OkHttpClient(), { packet(6, keyBody(k)) }, server.url("/releases").toString(), waits = emptyList())
    }

    @Test
    fun a_newer_reader_is_used_only_when_all_of_it_is_right() = runBlocking {
        val k = KeyPairGenerator.getInstance("RSA").apply { initialize(2048) }.generateKeyPair()
        val other = KeyPairGenerator.getInstance("RSA").apply { initialize(2048) }.generateKeyPair()
        val file = "#!/usr/bin/env python3\n".toByteArray() + zip("__main__.py" to "print(1)")
        val sum = MessageDigest.getInstance("SHA-256").digest(file).joinToString("") { "%02x".format(it) }
        val sums = "$sum  yt-dlp\n${"0".repeat(64)}  yt-dlp.exe\n".toByteArray()
        val t = tools()
        t.ready()
        says = { Ran(0, "2026.12.20\n".toByteArray(), "") }
        val r = Release(sums, signed(other, sums), file)
        val u = updates(t, r, k)
        // Signed by somebody else.
        assertNull(u.look())
        r.sig = signed(k, sums)
        // Not the file that was signed for.
        r.file = file + 1
        assertNull(u.look())
        r.file = file
        // It doesn't start on this phone.
        says = { Ran(1, ByteArray(0), "boom") }
        assertNull(u.look())
        assertEquals("2026.12.12", t.version)
        says = { Ran(0, "2026.12.20\n".toByteArray(), "") }
        assertEquals("2026.12.20", u.look())
        assertEquals("2026.12.20", t.version)
        assertTrue(t.isReady)
        // Nothing newer: nothing is fetched.
        val before = server.requestCount
        assertNull(u.look())
        assertEquals(before + 2, server.requestCount)
        // A start that fails later goes back to the one the app came with.
        t.afresh()
        assertEquals("2026.12.12", t.version)
        assertFalse(t.isReady)
        r.tag = "../../x"
        assertNull(u.look())
        assertNotNull(r)
    }
}
