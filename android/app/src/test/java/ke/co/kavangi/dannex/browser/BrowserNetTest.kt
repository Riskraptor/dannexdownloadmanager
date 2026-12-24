package ke.co.kavangi.dannex.browser

import android.content.ComponentName
import android.content.pm.PackageManager
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.video.PageMedia.Kind
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttp
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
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
import java.util.concurrent.TimeUnit

/** What the browser asks servers for itself, against one on this computer: a file's size, a stream's list, the shield's lists. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class BrowserNetTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val server = MockWebServer()
    private val asked = ConcurrentLinkedQueue<RecordedRequest>()
    private val answers = HashMap<String, (RecordedRequest) -> MockResponse>()
    private val scope = CoroutineScope(Dispatchers.Default + Job())

    @Before
    fun up() {
        // The list of the endings sites have is one of the app's files; the app reads it from its start.
        OkHttp.initialize(ApplicationProvider.getApplicationContext())
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                asked += request
                return answers[request.url.encodedPath]?.invoke(request) ?: MockResponse.Builder().code(404).build()
            }
        }
        server.start()
    }

    @After
    fun down() {
        scope.cancel()
        server.close()
    }

    /** One server under two names: two sites to a browser. */
    private fun here(path: String) = "http://localhost:${server.port}$path"
    private fun elsewhere(path: String) = "http://127.0.0.1:${server.port}$path"

    private fun body(text: String, type: String = "text/plain") = MockResponse.Builder().code(200).addHeader("Content-Type", type).body(text).build()
    private fun moved(url: String) = MockResponse.Builder().code(302).addHeader("Location", url).build()

    // ---- what stays with a site -------------------------------------------------------------------

    @Test
    fun two_peoples_sites_on_one_host_service_are_two_sites() {
        fun site(host: String) = Address.site("https://$host/x?y#z")
        assertEquals("example.co.ke", site("m.news.example.co.ke"))
        assertEquals("example.org", site("cdn.example.org"))
        assertEquals("example.org", site("www.example.org"))
        for (ending in listOf("github.io", "pages.dev", "blogspot.com", "netlify.app", "vercel.app", "asn.au", "blog.br", "co.uk", "or.ke")) {
            assertEquals("a.$ending", site("a.$ending"))
            assertEquals("a.$ending", site("www.a.$ending"))
            assertFalse(ending, SiteCookies.goWith("https://a.$ending/", "https://b.$ending/"))
            assertTrue(ending, SiteCookies.goWith("https://a.$ending/", "https://files.a.$ending/"))
        }
        // No site by the list: the very same host alone.
        assertEquals("localhost", site("localhost"))
        assertFalse(SiteCookies.goWith("http://192.168.1.7/", "http://192.168.1.8/"))
        assertTrue(SiteCookies.goWith("http://192.168.1.7/", "http://192.168.1.7:8080/"))
        assertFalse(SiteCookies.goWith("https://github.io/", "https://a.github.io/"))
        assertEquals("the one asked before doesn't stay", "example.org", site("example.org"))
        assertNull(Address.site("no address"))
        assertNull(Address.site(null))
    }

    @Test
    fun the_app_itself_reads_that_list_from_its_start() {
        // Without this part of the manifest every site would be its host alone.
        val app = ApplicationProvider.getApplicationContext<android.app.Application>()
        val start = app.packageManager.getProviderInfo(ComponentName(app, "androidx.startup.InitializationProvider"), PackageManager.GET_META_DATA)
        assertTrue(start.metaData.containsKey("okhttp3.internal.platform.PlatformInitializer"))
    }

    @Test
    fun another_site_is_told_where_from_and_not_which_page() {
        val page = "https://name:word@films.example/watch?v=5&me=7#at"
        assertEquals("https://films.example/watch?v=5&me=7", Referers.of(page, "https://films.example/one.mp4"))
        assertEquals("https://films.example/", Referers.of(page, "https://cdn.films.example/one.mp4"))
        assertEquals("https://films.example/", Referers.of(page, "https://other.example/one.mp4"))
        assertEquals("https://films.example/", Referers.of(page, "https://films.example:8443/one.mp4"))
        assertNull("not a word where others can read it", Referers.of(page, "http://films.example/one.mp4"))
        assertEquals("http://films.example:81/", Referers.of("http://films.example:81/a", "https://films.example/b"))
        assertEquals("https://films.example/", Referers.of("https://films.example/" + "x".repeat(5_000), "https://films.example/b"))
        assertNull(Referers.of(null, "https://films.example/"))
        assertNull(Referers.of("", "https://films.example/"))
        // What the page itself sent is kept at the same place, and cut down on the way to another.
        assertEquals("https://t.example/p?q", Referers.onward("https://t.example/p?q", "https://films.example/a", "https://films.example/b"))
        assertEquals("https://t.example/", Referers.onward("https://t.example/p?q", "https://films.example/a", "https://cdn.example/b"))
        assertNull(Referers.onward("https://t.example/p?q", "https://films.example/a", "http://films.example/b"))
        assertNull(Referers.onward(null, "https://films.example/a", "https://films.example/b"))
    }

    @Test
    fun what_a_page_sent_of_its_own_goes_to_no_other_site() {
        answers["/file"] = { moved(elsewhere("/real")) }
        answers["/within"] = { moved(here("/real")) }
        answers["/real"] = { body("x") }
        val web = OkHttpClient.Builder().addNetworkInterceptor(SiteCookies).build()
        fun get(url: String) = web.newCall(
            Request.Builder().url(url).header("Origin", "http://films.example").header("X-Key", "7").header("Referer", here("/page?me=7"))
                .header("User-Agent", "Phone").header("Range", "bytes=0-0").build(),
        ).execute().close()
        get(here("/file"))
        val (first, second) = asked.toList()
        assertEquals(listOf("http://films.example", "7", here("/page?me=7")), listOf("Origin", "X-Key", "Referer").map { first.headers[it] })
        assertEquals(listOf(null, null, here("/")), listOf("Origin", "X-Key", "Referer").map { second.headers[it] })
        assertEquals("what any request says goes on", listOf("Phone", "bytes=0-0"), listOf("User-Agent", "Range").map { second.headers[it] })
        asked.clear()
        get(here("/within"))
        assertEquals(listOf("7", here("/page?me=7")), listOf("X-Key", "Referer").map { asked.last().headers[it] })
    }

    @Test
    fun a_sites_cookies_go_to_no_other_site_it_sends_on_to() {
        answers["/file"] = { moved(elsewhere("/real")) }
        answers["/within"] = { moved(here("/real")) }
        answers["/real"] = { body("x") }
        val web = OkHttpClient.Builder().addNetworkInterceptor(SiteCookies).build()
        fun get(url: String) = web.newCall(Request.Builder().url(url).header("Cookie", "s=1").header("Authorization", "k").build()).execute().close()
        get(here("/file"))
        assertEquals(listOf("s=1", null), asked.map { it.headers["Cookie"] })
        assertEquals(listOf("k", null), asked.map { it.headers["Authorization"] })
        asked.clear()
        get(here("/within"))
        assertEquals(listOf("s=1", "s=1"), asked.map { it.headers["Cookie"] })
    }

    @Test
    fun cookies_stay_with_the_site_and_never_leave_a_secure_connection() {
        assertTrue(SiteCookies.goWith("https://example.org/a", "https://cdn.example.org/b"))
        assertFalse(SiteCookies.goWith("https://example.org/a", "https://example.net/b"))
        assertFalse(SiteCookies.goWith("https://example.org/a", "http://example.org/b"))
        assertTrue(SiteCookies.goWith("http://example.org/a", "https://example.org/b"))
        assertFalse(SiteCookies.goWith("https://one.co.ke/", "https://two.co.ke/"))
        assertFalse(SiteCookies.goWith("nothing", "nothing"))
    }

    // ---- asking about a file ----------------------------------------------------------------------

    @Test
    fun a_files_size_and_name_are_asked_for_as_the_page_would() = runBlocking {
        answers["/get"] = {
            MockResponse.Builder().code(206).addHeader("Content-Range", "bytes 0-0/7340032").addHeader("Content-Type", "video/mp4")
                .addHeader("Content-Disposition", "attachment; filename=\"Big River.mp4\"").body("x").build()
        }
        val f = PendingFile(here("/get"), "get", page = here("/page"), cookies = "s=1", userAgent = "Phone", headers = mapOf("Origin" to "x"))
        val l = FileLook { OkHttpClient() }.look(f)!!
        assertEquals(7_340_032, l.size)
        assertEquals("Big River.mp4", l.name)
        assertEquals("video/mp4", l.mime)
        val r = asked.single()
        assertEquals(listOf("bytes=0-0", "s=1", "Phone", here("/page"), "x"), listOf("Range", "Cookie", "User-Agent", "Referer", "Origin").map { r.headers[it] })
        val find = FileLook.learned(Find(f.url, Kind.VIDEO, "get.mp4"), l)
        assertEquals(7_340_032L to "Big River.mp4", find.size to find.name)
        assertTrue(find.looked)
    }

    @Test
    fun another_sites_file_is_asked_for_without_the_pages_whole_address() = runBlocking {
        answers["/get"] = { body("x") }
        val look = FileLook { OkHttpClient() }
        look.look(PendingFile(elsewhere("/get"), "get", page = here("/page?me=7")))
        assertEquals(here("/"), asked.last().headers["Referer"])
        // What the web view sent itself, when that was seen, comes first.
        look.look(PendingFile(elsewhere("/get"), "get", page = here("/page?me=7"), headers = mapOf("Referer" to "http://frame.example/")))
        assertEquals("http://frame.example/", asked.last().headers["Referer"])
        Thumbs { OkHttpClient() }.of(elsewhere("/get"), PendingFile(here("/film"), "film", page = here("/page?me=7")))
        assertEquals(here("/"), asked.last().headers["Referer"])
    }

    @Test
    fun a_server_that_says_no_or_shows_a_page_tells_no_size() = runBlocking {
        val look = FileLook { OkHttpClient() }
        val find = Find(here("/old.mp4"), Kind.VIDEO, "old.mp4")
        val no = look.look(PendingFile(find.url, find.name))!!
        assertFalse(no.ok)
        assertEquals(-1, FileLook.learned(find, no).size)
        answers["/old.mp4"] = { body("<html>Sign in</html>", "text/html") }
        val page = FileLook.learned(find, look.look(PendingFile(find.url, find.name)))
        assertEquals(-1, page.size)
        assertNull(page.mime)
        assertTrue("not asked over and over", page.looked)
        assertNull("no such server", look.look(PendingFile("http://127.0.0.1:1/x", "x")))
        assertNull(look.look(PendingFile("http://bad host/x", "x")))
    }

    @Test
    fun a_stream_is_read_for_its_length_and_qualities() = runBlocking {
        answers["/s/master.m3u8"] = { moved("/t/real.m3u8") }
        answers["/t/real.m3u8"] = { body("#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=1280x720\n720.m3u8\n", "application/vnd.apple.mpegurl") }
        val find = Find(here("/s/master.m3u8"), Kind.STREAM, "A film.mp4")
        val l = FileLook { OkHttpClient() }.look(PendingFile(find.url, find.name), Kind.STREAM)!!
        assertEquals(listOf(here("/t/720.m3u8")), l.stream?.parts)
        assertNull("a list is asked for whole", asked.first().headers["Range"])
        val known = FileLook.learned(find, l)
        assertEquals(720, known.height)
        assertEquals("a list's own name is no name", "A film.mp4", known.name)
    }

    private fun made(name: String, asked: MutableList<String>) = MadeFile(name, File(tmp.root, name)) { asked += name }

    @Test
    fun a_file_a_page_made_comes_in_pieces_or_not_at_all() {
        val asks = mutableListOf<String>()
        val made = made("a", asks)
        made.begins(3)
        assertTrue("nothing before its tab is looked at", asks.isEmpty())
        made.look()
        assertEquals(1, asks.size)
        made.add(byteArrayOf(1, 2))
        assertEquals(MadeFile.State.COMING, made.state.value)
        made.add(byteArrayOf(3), last = true)
        assertEquals(MadeFile.State.HERE, made.state.value)
        assertEquals("a piece is asked for when the one before is here", 2, asks.size)
        made.add(byteArrayOf(4))
        assertEquals("nothing after its end", listOf<Byte>(1, 2, 3), made.file.readBytes().toList())
        made.drop()
        assertFalse(made.file.exists())
        // An empty file is one too.
        val empty = made("b", asks).apply { look(); begins(0); add(ByteArray(0), last = true) }
        assertEquals(MadeFile.State.HERE, empty.state.value)
        assertTrue(empty.file.exists())
    }

    @Test
    fun a_large_file_waits_for_a_yes_after_its_first_part() {
        val asks = mutableListOf<String>()
        val made = made("large", asks)
        made.look()
        made.begins(3 * MadeFile.HOLD)
        val piece = ByteArray((MadeFile.HOLD / 4).toInt())
        repeat(4) { made.add(piece) }
        assertEquals(MadeFile.State.WAITING, made.state.value)
        assertEquals("no more is asked for", 4, asks.size)
        made.add(piece)
        assertEquals("nor taken", MadeFile.HOLD, made.file.length())
        made.want()
        assertEquals(5, asks.size)
        made.add(piece)
        made.add(piece, last = true)
        assertEquals(MadeFile.State.HERE, made.state.value)
        assertEquals(MadeFile.HOLD * 3 / 2, made.file.length())
        assertEquals(made.file.length(), made.size.value)
        made.drop()
    }

    @Test
    fun a_page_that_sends_what_nobody_asked_for_is_not_listened_to() {
        val asks = mutableListOf<String>()
        val early = made("early", asks)
        early.begins(5)
        early.add(byteArrayOf(1))
        assertEquals(MadeFile.State.BROKEN, early.state.value)
        assertFalse(early.file.exists())
        // Pieces with nothing in them, for ever.
        val idle = made("idle", asks).apply { look(); begins(5); add(ByteArray(0)) }
        assertEquals(MadeFile.State.BROKEN, idle.state.value)
        val huge = made("huge", asks).apply { look(); begins(Long.MAX_VALUE) }
        assertEquals(MadeFile.State.FULL, huge.state.value)
        assertEquals("its size was enough to say no", listOf("idle"), asks)
        huge.drop()
        assertEquals("and why is still said", MadeFile.State.FULL, huge.state.value)
    }

    // ---- the shield's lists -----------------------------------------------------------------------

    /** Keeps what it was given, and stops whatever has "ad" in its address. */
    private class FakeEngine(override val available: Boolean = true) : ShieldEngine {
        var compiled = 0
        var old = false
        override fun compile(lists: List<File>, out: File): Int {
            compiled++
            out.writeText(lists.joinToString("|") { it.readText() })
            old = false
            return 2
        }

        override fun load(engine: File) = !old && engine.exists()
        override fun blocks(url: String, source: String, kind: String) = "/ad/" in url
        override fun hides(url: String, classes: String?, ids: String?) = "#ad"
    }

    private var now = TimeUnit.DAYS.toMillis(20_000)
    private val lists get() = listOf(ShieldList("one.txt", "One", here("/one.txt")), ShieldList("two.txt", "Two", here("/two.txt")))
    private fun shield(engine: ShieldEngine, updated: MutableList<Long> = mutableListOf()) =
        Shield(File(tmp.root, "shield"), { OkHttpClient() }, scope, engine, lists, { now }) { updated += it }

    private suspend fun Shield.until(s: Shield.State) = withTimeout(10_000) { while (state.value != s) delay(10) }

    @Test
    fun the_lists_are_fetched_once_compiled_and_kept() = runBlocking {
        answers["/one.txt"] = { body("[Adblock Plus 2.0]\n/ad/") }
        answers["/two.txt"] = { body("! Title: Two\n/track/") }
        val engine = FakeEngine()
        val told = mutableListOf<Long>()
        val s = shield(engine, told)
        assertFalse("nothing is stopped before it is up", s.blocks(here("/ad/1"), here("/"), "image"))
        s.start { false }
        s.until(Shield.State.UP)
        assertEquals(listOf(now), told)
        assertEquals("Dannex", asked.first().headers["User-Agent"])
        assertTrue(s.blocks(here("/ad/1"), here("/"), "image"))
        assertFalse("the page itself is never stopped", s.blocks(here("/ad/1"), here("/"), "main_frame"))
        assertEquals("#ad", s.hides(here("/")))

        // The next start, the same week: nothing asked for, nothing compiled.
        asked.clear()
        now += TimeUnit.DAYS.toMillis(2)
        val again = shield(engine)
        again.start { true }
        again.until(Shield.State.UP)
        delay(200)
        assertEquals(0, asked.size)
        assertEquals(1, engine.compiled)

        // Days later: on an unmetered network only.
        now += TimeUnit.DAYS.toMillis(5)
        shield(engine).apply { start { false }; until(Shield.State.UP) }
        delay(200)
        assertEquals(0, asked.size)
        shield(engine).apply { start { true } }
        withTimeout(10_000) { while (engine.compiled < 2) delay(10) }
        assertEquals(2, asked.size)
    }

    @Test
    fun another_versions_engine_is_made_again_from_the_lists_at_hand() = runBlocking {
        answers["/one.txt"] = { body("! one") }
        answers["/two.txt"] = { body("! two") }
        val engine = FakeEngine()
        assertTrue(shield(engine).update())
        asked.clear()
        engine.old = true
        shield(engine).apply { start { false }; until(Shield.State.UP) }
        assertEquals(2, engine.compiled)
        assertEquals(0, asked.size)
    }

    @Test
    fun a_hotels_sign_in_page_is_no_list_and_a_failure_is_said() = runBlocking {
        answers["/one.txt"] = { body("! one") }
        answers["/two.txt"] = { body("<html>Welcome to our Wi-Fi</html>", "text/html") }
        val s = shield(FakeEngine())
        assertFalse(s.update())
        assertEquals(Shield.State.FAILED, s.state.value)
        assertFalse(File(tmp.root, "shield/two.txt").exists())
        // With lists of before, the shield stays up as it was.
        answers["/two.txt"] = { body("! two") }
        assertTrue(s.update())
        answers["/two.txt"] = { MockResponse.Builder().code(500).build() }
        assertFalse(s.update())
        assertEquals(Shield.State.UP, s.state.value)
        assertNotNull(s.hides(here("/")))
    }

    @Test
    fun without_its_library_there_is_no_shield_and_nothing_is_fetched() = runBlocking {
        val s = shield(FakeEngine(available = false))
        s.start { true }
        s.until(Shield.State.ABSENT)
        assertFalse(s.update())
        assertEquals(0, asked.size)
        assertFalse(s.blocks(here("/ad/1"), here("/"), "image"))
    }
}
