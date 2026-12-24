package ke.co.kavangi.dannex.browser

import android.app.Application
import android.net.Uri
import android.net.http.SslCertificate
import android.net.http.SslError
import android.os.Looper
import android.os.Message
import android.webkit.JsResult
import android.webkit.PageError
import android.webkit.SslErrorHandler
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers
import java.io.File

/**
 * The browser itself, with Robolectric's stand-in for the web view: the test plays the pages
 * (their requests, starts, failures, windows, downloads) and looks at what the tabs say.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class BrowserTest {
    private val app: Application get() = ApplicationProvider.getApplicationContext()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val db = BrowserDb.inMemory(ApplicationProvider.getApplicationContext())
    private var online = true
    private val gone = java.util.concurrent.CopyOnWriteArrayList<Pair<Long, Boolean>>()
    private lateinit var b: Browser

    private object Ads : ShieldEngine {
        override val available = true
        override fun compile(lists: List<File>, out: File) = 1
        override fun load(engine: File) = true
        override fun blocks(url: String, source: String, kind: String) = "//ads." in url
        override fun hides(url: String, classes: String?, ids: String?): String? = null
    }

    private fun browser(): Browser {
        val dir = File(app.filesDir, "browser/shield").apply { mkdirs() }
        File(dir, "engine.dat").writeText("rules")
        val http = { OkHttpClient() }
        return Browser(app, scope, BrowserSettingsStore(app, scope), db, Shield(dir, http, scope, Ads, emptyList()), http, { online }, { false }) { since, sites -> gone += since to sites }
    }

    @Before
    fun up() {
        b = browser()
        until { b.ready && b.shield.state.value == Shield.State.UP }
    }

    @After
    fun down() {
        scope.cancel()
        db.close()
    }

    /** What the app's threads and its main one still have to do is done, until [done]. */
    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "waited too long" }
            shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(50))
            Thread.sleep(10)
        }
    }

    private fun request(url: String, main: Boolean = false, method: String = "GET", gesture: Boolean = false, headers: Map<String, String> = emptyMap()) = object : WebResourceRequest {
        override fun getUrl(): Uri = Uri.parse(url)
        override fun isForMainFrame() = main
        override fun isRedirect() = false
        override fun hasGesture() = gesture
        override fun getMethod() = method
        override fun getRequestHeaders() = headers
    }

    private val Tab.view: PageView get() = web!!
    private val Tab.client: WebViewClient get() = shadowOf(view).webViewClient
    private val Tab.chrome get() = shadowOf(view).webChromeClient
    private val Tab.asked: String? get() = shadowOf(view).lastLoadedUrl

    /** [url] is asked for, and answers as a page with these [parts]. */
    private fun Tab.loads(url: String, vararg parts: String) {
        client.shouldInterceptRequest(view, request(url, main = true))
        client.onPageStarted(view, url, null)
        shadowOf(view).pushEntryToHistory(url)
        client.doUpdateVisitedHistory(view, url, false)
        parts.forEach { client.shouldInterceptRequest(view, request(it)) }
        client.onPageFinished(view, url)
        until { !telling.get() }
    }

    private fun typed(words: String): Tab {
        b.typed(words)
        return b.current!!
    }

    // ---- opening ----------------------------------------------------------------------------------

    @Test
    fun the_first_start_is_one_start_page() {
        assertEquals(1, b.tabs.size)
        assertTrue(b.current!!.isStart)
        assertTrue(b.before.isEmpty())
        assertFalse("nowhere to go back to", b.back(b.current!!))
    }

    @Test
    fun what_is_typed_opens_and_its_page_fills_the_tab() {
        val t = typed("films.example")
        assertEquals("https://films.example", t.asked)
        assertTrue(t.loading)
        t.loads("https://films.example/", "https://films.example/one.mp4", "https://films.example/app.js", "https://ads.example/film.mp4", "https://ads.example/x.js")
        t.chrome.onReceivedTitle(t.view, "Open films")
        assertFalse(t.loading)
        assertEquals("Open films", t.title)
        assertEquals(listOf("one.mp4"), t.finds.map { it.name })
        assertEquals("ads are stopped, and theirs is no find", 2, t.stopped)
        assertEquals(Lock.SECURE, t.lock)
        runBlocking {
            until { runBlocking { db.history().observe(5).first() }.singleOrNull()?.title == "Open films" }
            until { runBlocking { db.stopped().since(0).first() } == 2 }
        }
        // The next page counts anew.
        t.loads("https://films.example/two")
        assertTrue(t.finds.isEmpty())
        assertEquals(0, t.stopped)
    }

    @Test
    fun the_shield_goes_down_for_one_site_alone() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        b.shieldHere(t, up = false)
        t.loads("https://films.example/", "https://ads.example/x.js")
        assertEquals(0, t.stopped)
        assertTrue(b.shieldUp(t, "https://news.example/"))
        assertNull(t.client.shouldInterceptRequest(t.view, request("https://ads.example/x.js")))
    }

    @Test
    fun clearing_history_reaches_what_the_rest_of_the_app_knows_of_sites() {
        b.open("https://films.example/").loads("https://films.example/")
        until { runBlocking { db.history().observe(5).first() }.isNotEmpty() }
        b.forget(0, sitesToo = true)
        until { gone.isNotEmpty() }
        assertEquals(listOf(0L to true), gone.toList())
        assertTrue(runBlocking { db.history().observe(5).first() }.isEmpty())
    }

    @Test
    fun a_private_tab_writes_nothing_down() {
        val t = b.open("https://party.example/", isPrivate = true)
        t.loads("https://party.example/")
        t.chrome.onReceivedTitle(t.view, "A surprise")
        b.open("https://films.example/").loads("https://films.example/")
        until { runBlocking { db.history().observe(5).first() }.isNotEmpty() }
        assertEquals(listOf("https://films.example/"), runBlocking { db.history().observe(5).first() }.map { it.url })
        b.write(0)
        val file = File(app.filesDir, "browser/tabs.json")
        until { file.exists() && "films.example" in file.readText() }
        assertFalse("party.example" in file.readText())
        b.close(t)
        assertTrue(b.closed.none { "party" in it.url })
    }

    // ---- what doesn't open ------------------------------------------------------------------------

    private fun Tab.fails(url: String, code: Int) {
        client.shouldInterceptRequest(view, request(url, main = true))
        client.onReceivedError(view, request(url, main = true), PageError(code))
    }

    @Test
    fun an_address_typed_without_its_scheme_may_be_tried_without_a_secure_connection() {
        val t = typed("old.example")
        t.fails("https://old.example/", WebViewClient.ERROR_CONNECT)
        assertEquals(Trouble.NO_ANSWER, t.failure?.why)
        // The web view may tell of its own page for it, before or after: the failure stays.
        t.client.onPageStarted(t.view, "https://old.example/", null)
        assertNotNull(t.failure)
        b.tryOpen(t)
        assertNull(t.failure)
        assertEquals("http://old.example/", t.asked)
        online = false
        t.fails("http://old.example/", WebViewClient.ERROR_HOST_LOOKUP)
        assertEquals(Trouble.OFFLINE, t.failure?.why)
        // A picture that fails is no failure of the page.
        b.reload(t)
        t.client.onReceivedError(t.view, request("http://old.example/x.png"), PageError(WebViewClient.ERROR_CONNECT))
        assertNull(t.failure)
    }

    @Test
    fun a_bad_certificate_is_never_passed_and_back_shows_the_page_before() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/", "https://films.example/one.mp4")
        t.client.shouldInterceptRequest(t.view, request("https://shop.example/", main = true))
        val handler = ReflectionHelpers.callConstructor(SslErrorHandler::class.java)
        @Suppress("DEPRECATION")
        t.client.onReceivedSslError(t.view, handler, SslError(SslError.SSL_UNTRUSTED, SslCertificate("CN=shop", "CN=me", "", ""), "https://shop.example/"))
        assertTrue(shadowOf(handler).wasCancelCalled())
        assertFalse(shadowOf(handler).wasProceedCalled())
        assertEquals(Trouble.NOT_SAFE to CertProblem.UNTRUSTED, t.failure?.why to t.failure?.problem)
        assertEquals(Lock.BROKEN, t.lock)
        assertEquals("https://shop.example/", t.url)
        assertTrue(b.back(t))
        assertNull(t.failure)
        assertEquals("https://films.example/", t.url)
        assertEquals(listOf("one.mp4"), t.finds.map { it.name })
    }

    // ---- tabs -------------------------------------------------------------------------------------

    @Test
    fun the_tabs_come_back_after_a_restart_and_private_ones_do_not() {
        b.open("https://one.example/").loads("https://one.example/")
        b.open("https://party.example/", isPrivate = true).loads("https://party.example/")
        val two = b.open("https://two.example/")
        two.loads("https://two.example/")
        two.chrome.onReceivedTitle(two.view, "Two")
        b.write(0)
        val file = File(app.filesDir, "browser/tabs.json")
        until { file.exists() && "\"Two\"" in file.readText() }
        val next = browser()
        until { next.ready }
        assertEquals(setOf("https://one.example/", "https://two.example/"), next.tabs.filter { !it.isStart }.map { it.url }.toSet())
        assertTrue(next.tabs.none { it.isPrivate })
        assertEquals("away for a moment: right where one was", "https://two.example/", next.current?.url)
        assertEquals("the newest first", "Two", next.before.first().title)
        assertNull("no page is loaded until it is looked at", next.current?.web)
        // Shown, it loads.
        assertTrue(next.show(next.current!!, FrameLayout(app)))
        assertEquals("https://two.example/", next.current!!.asked)
    }

    @Test
    fun a_closed_tab_comes_back_with_undo_or_from_the_closed_ones() {
        val one = b.open("https://one.example/").also { it.loads("https://one.example/") }
        val two = b.open("https://two.example/", from = one).also { it.loads("https://two.example/") }
        assertEquals(b.tabs.indexOf(one) + 1, b.tabs.indexOf(two))
        b.close(two)
        assertSame("back to the one it came from", one, b.current)
        assertNull(two.web)
        val said = b.say!!
        assertEquals(Browser.Said.What.CLOSED, said.what)
        said.undo!!()
        assertSame(two, b.current)
        assertTrue(b.closed.isEmpty())
        b.close(two, quiet = true)
        b.reopen()
        assertEquals("https://two.example/", b.current?.url)
        b.closeAll(false)
        assertTrue(b.tabs.single().isStart)
        b.say!!.undo!!()
        assertEquals(listOf("https://one.example/", "https://two.example/"), b.tabs.filter { !it.isStart }.map { it.url })
    }

    @Test
    fun only_a_few_pages_are_alive_at_once() {
        val all = (1..7).map { i -> b.open("https://site$i.example/").also { it.loads("https://site$i.example/"); Thread.sleep(3) } }
        assertTrue("${b.tabs.count { it.web != null }} are", b.tabs.count { it.web != null } <= 4)
        assertNotNull(all.last().web)
        assertNotNull("its way back is kept", all.first().kept)
        assertEquals(7, b.tabs.count { !it.isStart })
    }

    // ---- windows, links, files --------------------------------------------------------------------

    private fun Tab.window(gesture: Boolean): Boolean {
        val transport = view.WebViewTransport()
        return chrome.onCreateWindow(view, false, gesture, Message.obtain(android.os.Handler(Looper.getMainLooper()), 0, transport))
    }

    @Test
    fun a_window_nobody_tapped_for_is_held_back_until_the_site_is_allowed() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        assertFalse(t.window(gesture = false))
        assertTrue(t.heldWindow)
        assertEquals(1, b.tabs.size)
        b.allowWindows(t)
        assertFalse(t.heldWindow)
        assertTrue(t.window(gesture = false))
        val new = b.current!!
        assertEquals(t.id, new.parent)
        new.loads("https://films.example/new")
        new.chrome.onCloseWindow(new.view)
        assertSame(t, b.current)
        // Its neighbour on the same host service is another site, and was allowed nothing.
        val one = typed("https://one.github.io/")
        one.loads("https://one.github.io/")
        b.allowWindows(one)
        assertTrue(b.sites.of(Address.site("https://one.github.io/else"), false).popups)
        one.loads("https://two.github.io/")
        assertFalse(one.window(gesture = false))
        b.select(t)
        // A page doesn't close a tab the person opened.
        t.chrome.onCloseWindow(t.view)
        assertTrue(t in b.tabs)
    }

    @Test
    fun a_download_is_asked_about_with_what_its_site_needs_and_the_page_stays() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/", "https://films.example/one.mp4")
        t.chrome.onReceivedTitle(t.view, "Open films")
        t.client.shouldInterceptRequest(t.view, request("https://films.example/get?id=5", main = true, headers = mapOf("Referer" to "https://films.example/list", "Accept" to "*/*")))
        shadowOf(t.view).downloadListener.onDownloadStart("https://films.example/get?id=5", "agent", "attachment; filename=\"Big River.zip\"", "application/zip; x=y", 5_000)
        val ask = b.asks.single() as AskSave
        assertEquals("Big River.zip", ask.file.name)
        assertEquals(5_000, ask.file.size)
        assertEquals("application/zip", ask.file.mime)
        assertEquals("https://films.example/", ask.file.page)
        assertEquals("as the web view asked for it", mapOf("Referer" to "https://films.example/list"), ask.file.headers)
        assertFalse(ask.file.posted)
        assertEquals("https://films.example/", t.url)
        assertEquals("the page's finds are still there", listOf("one.mp4"), t.finds.map { it.name })
        // Told twice of the same one: asked once.
        shadowOf(t.view).downloadListener.onDownloadStart("https://films.example/get?id=5", "agent", null, null, 0)
        assertEquals(1, b.asks.size)
    }

    @Test
    fun the_answer_to_a_form_is_said_to_be_one() {
        val t = typed("https://bank.example/")
        t.loads("https://bank.example/")
        t.client.shouldInterceptRequest(t.view, request("https://bank.example/statement", main = true, method = "POST"))
        shadowOf(t.view).downloadListener.onDownloadStart("https://bank.example/statement", "agent", null, "application/pdf", -1)
        val file = (b.asks.single() as AskSave).file
        assertTrue(file.posted)
        assertEquals("statement.pdf", file.name)
        assertEquals(-1, file.size)
    }

    @Test
    fun a_window_opened_only_for_a_file_goes_again() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        assertTrue(t.window(gesture = true))
        val w = b.current!!
        assertTrue(w !== t)
        shadowOf(w.view).downloadListener.onDownloadStart("https://films.example/one.zip", "agent", null, "application/zip", 9)
        assertSame(t, b.current)
        assertFalse(w in b.tabs)
        assertSame(t, b.asks.single().tab)
    }

    private fun Tab.gives(url: String, mime: String = "") = shadowOf(view).downloadListener.onDownloadStart(url, "agent", null, mime, 0)
    private fun Tab.touched() {
        shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(20))
        view.onTouch!!()
    }

    private val madeFiles: List<File> get() = File(app.cacheDir, "browser/made").listFiles().orEmpty().toList()

    @Test
    fun files_a_page_pushes_by_itself_are_held_back() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        repeat(50) { t.gives("https://films.example/$it.zip") }
        assertEquals(1, b.asks.size)
        assertTrue(t.heldFile)
        // Turned down: the page doesn't begin again by itself.
        b.dismiss(b.asks.single())
        t.gives("https://films.example/more.zip")
        assertTrue(b.asks.isEmpty())
        t.touched()
        t.gives("https://films.example/more.zip")
        assertEquals("more.zip", (b.asks.single() as AskSave).file.name)
        // The person lets it: until another page opens.
        b.allowFiles(t)
        assertFalse(t.heldFile)
        t.gives("https://films.example/1.zip")
        t.gives("https://films.example/2.zip")
        assertEquals(3, b.asks.size)
        t.loads("https://films.example/next")
        t.gives("https://films.example/3.zip")
        assertEquals(3, b.asks.size)
        assertTrue(t.heldFile)
    }

    @Test
    fun a_loop_of_files_a_page_makes_leaves_nothing_on_the_phone() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        assertTrue(b.show(t, FrameLayout(app)))
        repeat(50) { t.gives("data:text/csv,$it") }
        val file = (b.asks.single() as AskSave).file.made!!
        until { file.state.value == MadeFile.State.HERE }
        assertEquals(1, madeFiles.size)
        b.dismiss(b.asks.single())
        assertTrue(madeFiles.isEmpty())
        // Left by an app that was stopped in the middle: gone at the next start.
        File(app.cacheDir, "browser/made").mkdirs()
        File(app.cacheDir, "browser/made/left").writeText("x")
        val next = browser()
        until { next.ready }
        assertTrue(madeFiles.isEmpty())
    }

    @Test
    fun a_file_a_page_holds_is_handed_over_as_it_is_asked_for() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        val said = mutableListOf<String>()
        t.speaker = { said += it }
        t.names["blob:https://films.example/1"] = "notes.txt"
        t.gives("blob:https://films.example/1", "text/plain")
        val file = (b.asks.single() as AskSave).file
        val made = file.made!!
        assertEquals("notes.txt", file.name)
        assertEquals(listOf(PageScripts.give("blob:https://films.example/1", made.key)), said)
        b.begins(PageMessage.Size(made.key, 4))
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals("nobody looks at its tab yet", 1, said.size)
        assertTrue(b.show(t, FrameLayout(app)))
        until { said.size == 2 }
        assertEquals(PageScripts.next(made.key), said.last())
        piece(PageMessage.Piece(made.key, "eDt5Cg==", last = true))
        assertEquals(MadeFile.State.HERE, made.state.value)
        assertEquals("x;y\n", made.file.readText())
        b.dismiss(b.asks.single())
        assertEquals(PageScripts.drop(made.key), said.last())
        assertTrue(madeFiles.isEmpty())
    }

    @Test
    fun a_file_that_comes_before_its_name_takes_it_and_no_other_does() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        t.speaker = {}
        t.gives("blob:https://films.example/1", "text/plain")
        val first = b.asks.single() as AskSave
        assertEquals("download.txt", first.name)
        b.named(t, "blob:https://films.example/2", "other.txt")
        b.named(t, "blob:https://films.example/1", " ")
        assertEquals("download.txt", first.name)
        b.named(t, "blob:https://films.example/1", "my/notes")
        assertEquals("my_notes.txt", first.name)
        // Clicked again: that is the next file's name, not another one for this.
        b.named(t, "blob:https://films.example/1", "again.txt")
        assertEquals("my_notes.txt", first.name)
        assertEquals("again.txt", t.names["blob:https://films.example/1"])
        assertEquals("other.txt", t.names["blob:https://films.example/2"])
    }

    @Test
    fun a_file_goes_with_the_page_that_had_it_or_when_that_never_answers() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        assertTrue(b.show(t, FrameLayout(app)))
        t.speaker = {}
        t.gives("blob:https://films.example/1")
        val one = (b.asks.single() as AskSave).file.made!!
        b.begins(PageMessage.Size(one.key, 9))
        piece(PageMessage.Piece(one.key, "eDt5", last = false))
        assertEquals(1, madeFiles.size)
        t.loads("https://films.example/next")
        assertEquals(MadeFile.State.BROKEN, one.state.value)
        assertTrue(madeFiles.isEmpty())
        b.dismiss(b.asks.single())
        t.touched()
        t.gives("blob:https://films.example/2")
        val two = (b.asks.single() as AskSave).file.made!!
        shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(21))
        assertEquals(MadeFile.State.BROKEN, two.state.value)
    }

    @Test
    fun a_file_written_out_in_an_address_is_taken_in_once_its_tab_is_looked_at() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        shadowOf(t.view).downloadListener.onDownloadStart("data:text/csv;base64,eDt5", "agent", null, "", 0)
        val file = (b.asks.single() as AskSave).file
        assertEquals("download.csv", file.name)
        shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(200))
        assertTrue(madeFiles.isEmpty())
        assertTrue(b.show(t, FrameLayout(app)))
        until { file.made!!.state.value == MadeFile.State.HERE }
        assertEquals("x;y", file.made!!.file.readText())
        // Not wanted: nothing of it stays.
        b.dismiss(b.asks.single())
        assertFalse(file.made.file.exists())
    }

    @Test
    fun links_to_other_apps_are_asked_about_and_magnets_are_ours() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        assertTrue(t.client.shouldOverrideUrlLoading(t.view, request("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=River", gesture = true)))
        assertEquals("River", (b.asks.single() as AskMagnet).name)
        b.dismiss(b.asks.single())
        assertTrue(t.client.shouldOverrideUrlLoading(t.view, request("market://details?id=x", gesture = false)))
        assertTrue("nobody touched the page", b.asks.isEmpty())
        assertTrue(t.client.shouldOverrideUrlLoading(t.view, request("tel:+254700000000", gesture = true)))
        // No app on this "phone" takes it, or one does and the person is asked: never sent unasked.
        assertTrue(b.asks.singleOrNull() is AskLeave || b.say?.what == Browser.Said.What.NO_APP)
        assertNull(shadowOf(app).nextStartedActivity)
        assertFalse("a page stays", t.client.shouldOverrideUrlLoading(t.view, request("https://news.example/", gesture = true)))
    }

    // ---- what a page asks -------------------------------------------------------------------------

    @Test
    fun a_page_nobody_looks_at_asks_nothing() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        // The web view's own parts of an answer aren't in what apps may see.
        val told: Class<*> = Class.forName("android.webkit.JsResult\$ResultReceiver")
        fun alert(): JsResult = ReflectionHelpers.callConstructor(JsResult::class.java, ReflectionHelpers.ClassParameter(told, ReflectionHelpers.createNullProxy(told)))
        fun JsResult.yes(): Boolean = ReflectionHelpers.callInstanceMethod(this, "getResult")
        val first = alert()
        assertTrue(t.chrome.onJsAlert(t.view, t.url, "Hello", first))
        assertEquals("Hello", (b.asks.single() as AskPage).text)
        (b.asks.single() as AskPage).reply("")
        b.dismiss(b.asks.single())
        assertTrue(first.yes())
        b.open("https://news.example/")
        val second = alert()
        assertTrue(t.chrome.onJsConfirm(t.view, t.url, "Sure?", second))
        assertTrue(b.asks.isEmpty())
        assertFalse(second.yes())
    }

    @Test
    fun an_answer_kept_for_a_site_is_given_the_next_time() {
        val t = typed("https://maps.example/")
        t.loads("https://maps.example/")
        val got = mutableListOf<Boolean>()
        b.use(t, "https://maps.example", setOf(Use.PROTECTED_VIDEO), Any()) { got += it }
        (b.asks.single() as AskUse).reply(allowed = true, remember = true)
        b.dismiss(b.asks.single())
        b.use(t, "https://maps.example", setOf(Use.PROTECTED_VIDEO), Any()) { got += it }
        assertEquals(listOf(true, true), got)
        assertTrue(b.asks.isEmpty())
        // The camera needs Android's own yes as well: asked, whatever was kept.
        b.sites.change("https://maps.example", false) { it.copy(camera = true) }
        b.use(t, "https://maps.example", setOf(Use.CAMERA), Any()) { got += it }
        val ask = b.asks.single() as AskUse
        assertEquals(listOf(android.Manifest.permission.CAMERA), b.missing(ask.uses))
        // The page goes on to another: its question goes with it, answered no.
        t.loads("https://maps.example/other")
        assertTrue(b.asks.isEmpty())
        assertEquals(listOf(true, true, false), got)
    }

    @Test
    fun a_page_whose_process_was_stopped_says_so_and_comes_back() {
        val t = typed("https://films.example/")
        t.loads("https://films.example/")
        val was = t.view
        assertTrue(t.client.onRenderProcessGone(was, object : android.webkit.RenderProcessGoneDetail() {
            override fun didCrash() = false
            override fun rendererPriorityAtExit() = 0
        }))
        assertEquals(Trouble.STOPPED, t.failure?.why)
        assertTrue(shadowOf(was as WebView).wasDestroyCalled())
        b.reload(t)
        assertNull(t.failure)
        assertEquals("https://films.example/", t.asked)
    }
}
