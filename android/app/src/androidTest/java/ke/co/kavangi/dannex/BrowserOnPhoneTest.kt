package ke.co.kavangi.dannex

import android.content.Context
import android.content.ContextWrapper
import android.webkit.CookieManager
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import ke.co.kavangi.dannex.browser.AskSave
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.BrowserDb
import ke.co.kavangi.dannex.browser.BrowserSettingsStore
import ke.co.kavangi.dannex.browser.MadeFile
import ke.co.kavangi.dannex.browser.Privates
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.ShieldEngine
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.browser.Trouble
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.net.ServerSocket
import java.util.concurrent.ConcurrentLinkedQueue

/**
 * The browser with the phone's own web view, against pages served on the phone itself: what its
 * script finds, what the shield stops, downloads with the page's cookies, files a page makes, a
 * page that doesn't answer, and private tabs kept apart. Its files are in a folder of its own.
 */
@RunWith(AndroidJUnit4::class)
class BrowserOnPhoneTest {
    private val app: Context = ApplicationProvider.getApplicationContext()
    private val root = File(app.cacheDir, "ddm-test-browser")
    private val apart = object : ContextWrapper(app) {
        override fun getFilesDir() = File(root, "files").apply { mkdirs() }
        override fun getCacheDir() = File(root, "cache").apply { mkdirs() }
        override fun getApplicationContext(): Context = app
    }
    private val server = MockWebServer()
    private val asked = ConcurrentLinkedQueue<RecordedRequest>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var db: BrowserDb
    private lateinit var b: Browser
    private lateinit var scenario: ActivityScenario<ComponentActivity>
    private lateinit var frame: FrameLayout

    private object Ads : ShieldEngine {
        override val available = true
        override fun compile(lists: List<File>, out: File) = 1
        override fun load(engine: File) = true
        override fun blocks(url: String, source: String, kind: String) = "//ads." in url
        override fun hides(url: String, classes: String?, ids: String?) = if (classes == null) ".advert" else null
    }

    private fun at(path: String) = "http://localhost:${server.port}$path"

    private val page get() = """<!doctype html><title>Open films</title>
        <video src="/one.mp4" controls title="One film"></video>
        <p class="advert" id="ad">Buy this</p>
        <a href="/kit.zip">Press kit</a> <a id="get" href="/get?id=5">Get it</a> <a id="made" download="notes.txt">Notes</a>
        <img src="http://ads.localhost:${server.port}/banner.png">
        <script>document.getElementById("made").href = URL.createObjectURL(new Blob(["made here"], {type: "text/plain"}))</script>"""

    @Before
    fun up() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                asked += request
                val r = MockResponse.Builder()
                return when (request.url.encodedPath) {
                    "/" -> r.addHeader("Content-Type", "text/html; charset=utf-8").addHeader("Set-Cookie", "session=abc; Path=/").body(page).build()
                    "/two" -> r.addHeader("Content-Type", "text/html").body("<title>Two</title>Two").build()
                    "/get" -> r.addHeader("Content-Type", "application/zip").addHeader("Content-Disposition", "attachment; filename=\"Big River.zip\"").body("zip").build()
                    else -> r.code(404).build()
                }
            }
        }
        server.start()
        File(root, "files/browser/shield").mkdirs()
        File(root, "files/browser/shield/engine.dat").writeText("rules")
        db = BrowserDb.inMemory(app)
        val http = { OkHttpClient() }
        scenario = ActivityScenario.launch(ComponentActivity::class.java)
        scenario.onActivity { a ->
            frame = FrameLayout(a)
            a.setContentView(frame)
            b = Browser(apart, scope, BrowserSettingsStore(app, scope), db, Shield(File(root, "files/browser/shield"), http, scope, Ads, emptyList()), http, { true }, { false })
        }
        until("the browser is ready") { b.ready && b.shield.state.value == Shield.State.UP }
    }

    @After
    fun down() {
        onMain { b.tabs.toList().forEach { b.close(it, quiet = true) } }
        scenario.close()
        scope.cancel()
        db.close()
        server.close()
        root.deleteRecursively()
    }

    private fun onMain(f: () -> Unit) = InstrumentationRegistry.getInstrumentation().runOnMainSync(f)

    private fun until(what: String, ms: Long = 20_000, done: () -> Boolean) {
        val end = System.currentTimeMillis() + ms
        var ok = false
        while (!ok) {
            onMain { ok = done() }
            if (!ok) {
                assertTrue(what, System.currentTimeMillis() < end)
                Thread.sleep(50)
            }
        }
    }

    private fun open(url: String, isPrivate: Boolean = false): Tab {
        lateinit var t: Tab
        onMain {
            t = b.open(url, isPrivate)
            b.show(t, frame)
        }
        until("$url opened") { !t.loading && t.title.isNotEmpty() }
        return t
    }

    private fun script(t: Tab, js: String): String {
        var answer: String? = null
        onMain { t.web!!.evaluateJavascript(js) { answer = it } }
        until("the page answered") { answer != null }
        return answer!!
    }

    @Test
    fun a_pages_film_and_files_are_found_and_its_ads_are_stopped() {
        val t = open(at("/"))
        until("the film and the kit are found: ${t.finds.map { it.name }}") { t.finds.any { it.url == at("/one.mp4") } && t.finds.any { it.url == at("/kit.zip") } }
        onMain { assertTrue(t.finds.first().playing) }
        until("the banner was stopped") { t.stopped >= 1 }
        assertTrue(asked.none { it.url.encodedPath == "/banner.png" })
        val end = System.currentTimeMillis() + 20_000
        while (script(t, "getComputedStyle(document.getElementById('ad')).display") != "\"none\"") {
            assertTrue("the advert's place is closed up", System.currentTimeMillis() < end)
            Thread.sleep(50)
        }
    }

    @Test
    fun a_download_is_asked_about_with_the_pages_cookies_and_the_page_stays() {
        val t = open(at("/"))
        until("the film is found") { t.finds.any { it.url == at("/one.mp4") } }
        script(t, "document.getElementById('get').click()")
        until("the person is asked") { b.asks.any { it is AskSave } }
        onMain {
            val f = (b.asks.single() as AskSave).file
            assertEquals("Big River.zip", f.name)
            assertEquals("session=abc", f.cookies)
            assertEquals(at("/"), f.page)
            assertEquals(at("/"), t.url)
            assertFalse("sites aren't told of another app", "; wv" in f.userAgent.orEmpty())
            assertTrue("the film is still listed", t.finds.any { it.url == at("/one.mp4") })
        }
    }

    @Test
    fun a_file_the_page_makes_comes_whole_with_its_name() {
        val t = open(at("/"))
        script(t, "document.getElementById('made').click()")
        until("the person is asked") { b.asks.any { it is AskSave } }
        val ask = b.asks.single() as AskSave
        until("it has its name: ${ask.name}") { ask.name == "notes.txt" }
        val f = ask.file
        until("it is here") { f.made!!.state.value == MadeFile.State.HERE }
        assertEquals("made here", f.made!!.file.readText())
    }

    @Test
    fun a_page_that_does_not_answer_says_so_and_back_shows_the_one_before() {
        val t = open(at("/"))
        // A port nothing listens on any more (a web view asks some low ones nothing at all).
        val shut = ServerSocket(0).use { it.localPort }
        onMain { b.go(t, "http://localhost:$shut/") }
        until("it says so") { t.failure != null }
        onMain { assertEquals(Trouble.NO_ANSWER, t.failure!!.why) }
        Thread.sleep(1_000)
        onMain {
            assertEquals("the failure stays", Trouble.NO_ANSWER, t.failure?.why)
            assertTrue(b.back(t))
        }
        until("the page before") { !t.loading && t.url == at("/") }
        onMain { assertNull(t.failure) }
    }

    @Test
    fun a_tab_let_go_comes_back_with_its_way_back() {
        val t = open(at("/"))
        onMain { b.go(t, at("/two")) }
        until("the second page") { t.title == "Two" && !t.loading }
        onMain {
            b.close(t)
            assertNull(t.web)
            b.say!!.undo!!()
            b.show(t, frame)
        }
        until("it is back") { t.canGoBack && !t.loading }
        onMain { b.back(t) }
        until("and so is the page before") { t.url == at("/") && !t.loading }
    }

    @Test
    fun a_private_tab_has_cookies_of_its_own() {
        open(at("/"))
        if (!Privates.apart) return
        val t = open(at("/"), isPrivate = true)
        asked.clear()
        onMain { b.go(t, at("/two")) }
        until("the second page") { t.title == "Two" }
        assertEquals("session=abc", asked.first { it.url.encodedPath == "/two" }.headers["Cookie"])
        onMain { b.close(t) }
        val again = open(at("/"), isPrivate = true)
        assertNull("nothing of the last private tab is left", asked.last { it.url.encodedPath == "/" }.headers["Cookie"])
        onMain { b.close(again) }
        assertEquals("the usual tabs keep theirs", "session=abc", CookieManager.getInstance().getCookie(at("/")))
    }
}
