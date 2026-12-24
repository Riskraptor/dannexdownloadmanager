package ke.co.kavangi.dannex.ui.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.BookmarkEntity
import ke.co.kavangi.dannex.browser.CertLook
import ke.co.kavangi.dannex.browser.CertProblem
import ke.co.kavangi.dannex.browser.Failure
import ke.co.kavangi.dannex.browser.Find
import ke.co.kavangi.dannex.browser.Held
import ke.co.kavangi.dannex.browser.Known
import ke.co.kavangi.dannex.browser.Lock
import ke.co.kavangi.dannex.browser.MadeFile
import ke.co.kavangi.dannex.browser.SearchEngine
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.SiteEntity
import ke.co.kavangi.dannex.browser.Trouble
import ke.co.kavangi.dannex.browser.Use
import ke.co.kavangi.dannex.browser.VisitEntity
import ke.co.kavangi.dannex.ui.browser.AddressContent
import ke.co.kavangi.dannex.ui.browser.BarDeeds
import ke.co.kavangi.dannex.ui.browser.BarLook
import ke.co.kavangi.dannex.ui.browser.Before
import ke.co.kavangi.dannex.ui.browser.BookmarksContent
import ke.co.kavangi.dannex.ui.browser.BottomBar
import ke.co.kavangi.dannex.ui.browser.FindsContent
import ke.co.kavangi.dannex.ui.browser.HeldContent
import ke.co.kavangi.dannex.ui.browser.HeldDeeds
import ke.co.kavangi.dannex.ui.browser.HeldLine
import ke.co.kavangi.dannex.ui.browser.HistoryContent
import ke.co.kavangi.dannex.ui.browser.MenuContent
import ke.co.kavangi.dannex.ui.browser.MenuDeeds
import ke.co.kavangi.dannex.ui.browser.MenuLook
import ke.co.kavangi.dannex.ui.browser.NoWebView
import ke.co.kavangi.dannex.ui.browser.Offer
import ke.co.kavangi.dannex.ui.browser.SaveContent
import ke.co.kavangi.dannex.ui.browser.SaveLook
import ke.co.kavangi.dannex.ui.browser.ShieldContent
import ke.co.kavangi.dannex.ui.browser.SiteContent
import ke.co.kavangi.dannex.ui.browser.SlimBar
import ke.co.kavangi.dannex.ui.browser.StartContent
import ke.co.kavangi.dannex.ui.browser.StartDeeds
import ke.co.kavangi.dannex.ui.browser.StartLook
import ke.co.kavangi.dannex.ui.browser.TabLook
import ke.co.kavangi.dannex.ui.browser.TabsContent
import ke.co.kavangi.dannex.ui.browser.TabsDeeds
import ke.co.kavangi.dannex.ui.browser.Tile
import ke.co.kavangi.dannex.ui.browser.TopBar
import ke.co.kavangi.dannex.ui.browser.TroublePage
import ke.co.kavangi.dannex.ui.browser.UseCard
import ke.co.kavangi.dannex.ui.oneui.FloatingNav
import ke.co.kavangi.dannex.ui.oneui.NavItem
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.video.PageMedia.Kind
import org.junit.Before as Beforehand
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.util.Date

/**
 * The browser's screens, drawn from the parts the screens use: made-up sites, drawn pictures. (A
 * web view itself can't be drawn on a computer: the page under the bars is a stand-in.)
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class BrowserShotsTest {
    @get:Rule val rule = createComposeRule()

    @Beforehand fun on() = Shots.requireOn()

    // ---- stand-ins --------------------------------------------------------------------------------

    /** A landscape, different for each [seed]: no photograph of anyone's. */
    private fun scene(seed: Int, w: Int = 480, h: Int = 270): Bitmap {
        val skies = listOf(0xFF23406E to 0xFFF2B36B, 0xFF0F4C5C to 0xFFBFE3D0, 0xFF4B2E5E to 0xFFF4A08A, 0xFF1D3557 to 0xFFA8DADC, 0xFF5A4636 to 0xFFF3DDA3)
        val (top, low) = skies[seed % skies.size]
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(b)
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        p.shader = LinearGradient(0f, 0f, 0f, h * 0.8f, top.toInt(), low.toInt(), Shader.TileMode.CLAMP)
        c.drawRect(0f, 0f, w.toFloat(), h.toFloat(), p)
        p.shader = null
        p.color = 0xCCFFF3D6.toInt()
        c.drawCircle(w * (0.25f + 0.13f * (seed % 5)), h * 0.42f, h * 0.10f, p)
        for (k in 0..2) {
            p.color = (0xFF000000 or (top and 0xFEFEFE shr 1) + 0x0A0A0A * (2 - k)).toInt()
            val y = h * (0.58f + 0.13f * k)
            c.drawPath(
                Path().apply {
                    moveTo(0f, h.toFloat())
                    lineTo(0f, y)
                    cubicTo(w * 0.25f, y - h * (0.22f - 0.05f * k) * (1 + seed % 3) / 2, w * 0.45f, y + h * 0.08f, w * 0.62f, y - h * 0.06f * (1 + seed % 2))
                    cubicTo(w * 0.8f, y - h * 0.2f, w * 0.92f, y, w.toFloat(), y - h * 0.05f)
                    lineTo(w.toFloat(), h.toFloat())
                    close()
                },
                p,
            )
        }
        return b
    }

    private val pictures = List(5) { scene(it) }
    private val tall = List(5) { scene(it + 2, 360, 470) }

    /** A page of a made-up site, where the web view is. */
    @Composable
    private fun BoxScope.FakePage(top: Int = 60) {
        val dark = Ddm.colors.dark
        Column(Modifier.fillMaxSize().background(if (dark) Color(0xFF121417) else Color.White).padding(top = top.dp)) {
            Image(pictures[0].asImageBitmap(), contentDescription = null, modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f), contentScale = ContentScale.Crop)
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                val ink = if (dark) Color(0xFFE6E8EB) else Color(0xFF15181C)
                Text("The river at first light", color = ink, fontSize = 25.sp, fontWeight = FontWeight.Bold)
                repeat(3) { Text("A short film about a valley, its river and the people who live by it, free for anyone to watch, keep and show.", color = ink.copy(alpha = 0.78f), fontSize = 16.sp, lineHeight = 24.sp) }
                Image(pictures[1].asImageBitmap(), contentDescription = null, modifier = Modifier.fillMaxWidth().height(180.dp).clip(RoundedCornerShape(10.dp)), contentScale = ContentScale.Crop)
            }
        }
    }

    @Composable
    private fun Nav() = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        FloatingNav(
            items = listOf(
                NavItem(stringResource(R.string.tab_phone), Icons.Outlined.Download, Icons.Rounded.Download, "p"),
                NavItem(stringResource(R.string.tab_browser), Icons.Outlined.Public, Icons.Rounded.Public, "b"),
                NavItem(stringResource(R.string.tab_search), Icons.Outlined.Search, Icons.Rounded.Search, "s"),
                NavItem(stringResource(R.string.tab_computers), Icons.Outlined.Computer, Icons.Rounded.Computer, "c"),
                NavItem(stringResource(R.string.tab_player), Icons.Outlined.PlayCircle, Icons.Rounded.PlayCircle, "l"),
            ),
            selected = 1, onSelect = {},
        )
    }

    @Composable
    private fun Sheet(content: @Composable ColumnScope.() -> Unit) {
        Box(Modifier.fillMaxSize()) {
            FakePage()
            Box(Modifier.fillMaxSize().background(Color(0x66000000)).padding(top = 40.dp), contentAlignment = Alignment.BottomCenter) {
                Column(
                    Modifier.padding(10.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(Ddm.colors.raised).verticalScroll(rememberScrollState()).padding(top = 18.dp),
                    content = content,
                )
            }
        }
    }

    private fun shoot(name: String, looks: List<Look> = Look.ALL, content: @Composable () -> Unit) = rule.shoot("browser", name, looks, content = content)

    // ---- the start page ---------------------------------------------------------------------------

    private val tiles = listOf(
        Tile("https://films.example/", "Open films", "films.example"), Tile("https://news.example/", "The News", "news.example"),
        Tile("", "Recipes", "", folder = true), Tile("https://maps.example/", "Maps", "maps.example"),
        Tile("https://music.example/", "Free music", "music.example"), Tile("https://library.example/", "The library", "library.example"),
    )
    private val start = StartLook(
        bookmarks = tiles, moreBookmarks = true,
        top = listOf(Tile("https://weather.example/", "weather.example", "weather.example"), Tile("https://forum.example/", "forum.example", "forum.example"), Tile("https://books.example/", "books.example", "books.example"), Tile("https://learn.example/", "learn.example", "learn.example")),
        before = listOf(
            Before(1, "The river at first light", "films.example", tall[0]), Before(2, "Ten dishes for a cold evening", "food.example", tall[1]),
            Before(3, "How clouds form", "learn.example", null),
        ),
        week = 1_284, tabs = 4,
    )

    @Test fun start() = shoot("start") { Box(Modifier.fillMaxSize()) { StartContent(start, StartDeeds()); Nav() } }

    @Test fun start_first_day() = shoot("start-first") { Box(Modifier.fillMaxSize()) { StartContent(StartLook(shield = Shield.State.FETCHING), StartDeeds()); Nav() } }

    @Test fun start_private() = shoot("start-private") { Box(Modifier.fillMaxSize()) { StartContent(StartLook(isPrivate = true, tabs = 2), StartDeeds()); Nav() } }

    @Test @Config(qualifiers = "w860dp-h400dp-land-xhdpi")
    fun start_wide() = shoot("start-wide", listOf(Look.DARK, Look.LIGHT)) { Box(Modifier.fillMaxSize()) { StartContent(start, StartDeeds()) } }

    // ---- over a page ------------------------------------------------------------------------------

    private val bar = BarLook("films.example", back = true, finds = 4, tabs = 3, stopped = 12)

    @Composable
    private fun Page(look: BarLook, over: @Composable BoxScope.() -> Unit = {}) = Box(Modifier.fillMaxSize()) {
        FakePage()
        TopBar(look, BarDeeds(), Modifier.align(Alignment.TopCenter))
        over()
        BottomBar(look, BarDeeds(), Modifier.align(Alignment.BottomCenter))
    }

    @Test fun page() = shoot("page") { Page(bar) }

    @Test fun page_loading() = shoot("page-loading", listOf(Look.DARK, Look.LIGHT)) {
        Page(bar.copy(shown = "how to mend a bicycle tyre", loading = true, progress = 45, finds = 0, stopped = null, tabs = 120, lock = Lock.OPEN, forward = true))
    }

    @Test fun page_private() = shoot("page-private", listOf(Look.DARK, Look.LIGHT)) { Page(bar.copy(isPrivate = true, finds = 1, tabs = 1)) }

    @Test fun page_window_held() = shoot("page-window") { Page(bar) { HeldLine(false, {}, Modifier.align(Alignment.TopCenter).padding(top = 60.dp)) } }

    @Test fun page_files_held() = shoot("page-files") { Page(bar) { HeldLine(true, {}, Modifier.align(Alignment.TopCenter).padding(top = 60.dp)) } }

    @Test @Config(qualifiers = "w860dp-h400dp-land-xhdpi")
    fun page_wide() = shoot("page-wide", listOf(Look.DARK, Look.LIGHT, Look.RTL)) { Box(Modifier.fillMaxSize()) { FakePage(); SlimBar(bar, BarDeeds(), Modifier.align(Alignment.TopCenter)) } }

    // ---- the address ------------------------------------------------------------------------------

    @Test fun address() = shoot("address") {
        AddressContent(
            TextFieldValue("river", TextRange(5)), {}, SearchEngine.DUCKDUCKGO, false,
            listOf(
                Offer(Known("https://films.example/river", "The river at first light", 1, 6, bookmark = true)),
                Offer(Known("https://learn.example/rivers/how-they-form", "How rivers form", 1, 2)),
                Offer(Known("https://news.example/2026/river-park", "A new park by the river", 1, 1)),
            ),
            untouched = false, icon = { null }, onPaste = {}, onGo = {}, onOffer = {}, onFill = {}, onClose = {},
        )
    }

    // ---- what a page holds ------------------------------------------------------------------------

    private val finds = listOf(
        Find("https://films.example/river/master.m3u8", Kind.STREAM, "The river at first light.mp4", seconds = 754, height = 1080, playing = true, looked = true),
        Find("https://films.example/river-making-of.mp4", Kind.VIDEO, "river-making-of.mp4", "video/mp4", 148L shl 20, seconds = 312, height = 720, looked = true),
        Find("https://films.example/river-theme.mp3", Kind.AUDIO, "river-theme.mp3", "audio/mpeg", 5_400_000, seconds = 201, looked = true),
        Find("https://films.example/river.en.vtt", Kind.SUBTITLES, "river.en.vtt", "text/vtt", 41_000, looked = true),
        Find("https://films.example/press-kit.zip", Kind.FILE, "press-kit.zip", "application/zip", 22L shl 20, looked = true),
        Find("https://films.example/live.m3u8", Kind.STREAM, "Live from the valley.mp4", live = true, looked = true),
    )

    @Composable
    private fun picture(f: Find): Bitmap? = when (f.kind) {
        Kind.STREAM -> pictures[0].takeIf { f.playing }
        Kind.VIDEO -> pictures[3]
        Kind.IMAGE -> pictures[f.order % pictures.size]
        else -> null
    }

    @Test fun found() = shoot("found") { Sheet { FindsContent("films.example", finds, picture = { picture(it) }, ticked = finds.take(3).map { it.key }.toSet()) } }

    @Test fun found_video_page() = shoot("found-video") {
        Sheet { FindsContent("tube.example", listOf(finds[3]), video = true, pieces = true, picture = { null }) }
    }

    @Test fun found_locked() = shoot("found-locked", listOf(Look.DARK, Look.LONG)) {
        Sheet { FindsContent("cinema.example", listOf(finds[0].copy(locked = true, playing = false), finds[2]), locked = true, picture = { picture(it) }) }
    }

    @Test fun found_only_protected() = shoot("found-protected", listOf(Look.LIGHT, Look.RTL)) {
        Sheet { FindsContent("cinema.example", listOf(finds[0].copy(locked = true, playing = false)), locked = true, picture = { picture(it) }) }
    }

    @Test fun found_nothing() = shoot("found-none") { Sheet { FindsContent("learn.example", emptyList()) } }

    // ---- saving -----------------------------------------------------------------------------------

    @Test fun save() = shoot("save") { Sheet { SaveContent(SaveLook("Big River (1080p).mp4", 734_003_200, from = "films.example", folder = "Download/DDM")) } }

    @Test fun save_after_a_form() = shoot("save-form", listOf(Look.LIGHT, Look.LONG)) {
        Sheet { SaveContent(SaveLook("statement-2026-11.pdf", 184_000, from = "bank.example", folder = "Download/DDM", posted = true)) }
    }

    @Test fun save_a_pages_own_file() = shoot("save-made") {
        Sheet { SaveContent(SaveLook("drawing.svg", 92_000_000, from = "draw.example", folder = "Download/DDM", made = MadeFile.State.COMING, part = 0.45f)) }
    }

    @Test fun save_without_room() = shoot("save-full", listOf(Look.LIGHT, Look.LONG)) {
        Sheet { SaveContent(SaveLook("drawing.svg", 92_000_000, from = "draw.example", folder = "Download/DDM", made = MadeFile.State.FULL)) }
    }

    // ---- tabs, bookmarks, history -----------------------------------------------------------------

    private val tabs = listOf(
        TabLook(1, "The river at first light", "films.example", tall[0], current = true), TabLook(2, "Ten dishes for a cold evening", "food.example", tall[1]),
        TabLook(3, "How clouds form", "learn.example", tall[3]), TabLook(4, "", "", start = true), TabLook(5, "The News", "news.example"),
    )

    @Test fun tabs() = shoot("tabs") { TabsContent(tabs, 5, 1, isPrivate = false, asList = false, deeds = TabsDeeds()) }

    @Test fun tabs_list() = shoot("tabs-list", listOf(Look.DARK, Look.LONG)) { TabsContent(tabs, 5, 1, isPrivate = false, asList = true, deeds = TabsDeeds()) }

    @Test fun tabs_private() = shoot("tabs-private", listOf(Look.DARK, Look.LIGHT)) {
        TabsContent(listOf(TabLook(9, "How to plan a surprise", "party.example", current = true)), 5, 1, isPrivate = true, asList = false, deeds = TabsDeeds())
    }

    @Test fun tabs_private_none() = shoot("tabs-private-none", listOf(Look.DARK, Look.LIGHT)) { TabsContent(emptyList(), 5, 0, isPrivate = true, asList = false, deeds = TabsDeeds()) }

    private val marks = listOf(
        BookmarkEntity(1, 0, "Recipes", null), BookmarkEntity(2, 0, "School", null), BookmarkEntity(3, 0, "Open films", "https://films.example/"),
        BookmarkEntity(4, 0, "The News", "https://news.example/"), BookmarkEntity(5, 0, "How clouds form, and why some of them bring rain while others never do", "https://learn.example/clouds"),
    )

    @Test fun bookmarks() = shoot("bookmarks") { BookmarksContent(stringResource(R.string.browser_bookmarks), marks, { if (it == 1L) 12 else 1 }, true, { null }) }

    @Test fun bookmarks_none() = shoot("bookmarks-none", listOf(Look.LIGHT, Look.RTL)) { BookmarksContent(stringResource(R.string.browser_bookmarks), emptyList(), { 0 }, true, { null }) }

    private val today = 20_441L
    private val visits = listOf(
        VisitEntity(1, "https://films.example/river", "The river at first light", today, today * 86_400_000 + 51_000_000), VisitEntity(2, "https://food.example/ten", "Ten dishes for a cold evening", today, today * 86_400_000 + 40_000_000),
        VisitEntity(3, "https://news.example/", "The News", today - 1, (today - 1) * 86_400_000 + 70_000_000, 3), VisitEntity(4, "https://learn.example/clouds", "How clouds form", today - 1, (today - 1) * 86_400_000 + 30_000_000),
        VisitEntity(5, "https://maps.example/", "Maps", today - 6, (today - 6) * 86_400_000 + 30_000_000),
    )

    @Test fun history() = shoot("history") { HistoryContent(visits, true, true, "", today, { null }, onClear = {}) }

    @Test fun history_off() = shoot("history-off", listOf(Look.DARK, Look.LONG)) { HistoryContent(emptyList(), true, false, "", today, { null }) }

    // ---- shield, site, menu -----------------------------------------------------------------------

    @Test fun shield() = shoot("shield") { Sheet { ShieldContent("films.example", Shield.State.UP, true, true, 12, 1_284) } }

    @Test fun shield_down_here() = shoot("shield-down", listOf(Look.DARK, Look.LIGHT)) { Sheet { ShieldContent("films.example", Shield.State.UP, true, false, 0, 1_284) } }

    @Test fun shield_absent() = shoot("shield-absent", listOf(Look.LIGHT, Look.LONG)) { Sheet { ShieldContent("films.example", Shield.State.ABSENT, true, true, 0, 0) } }

    private val certificate = CertLook(
        "films.example", "Open Films Foundation", "Example Trust, Example CA 3", Date(1_790_000_000_000), Date(1_797_800_000_000),
        listOf("films.example", "www.films.example"), 3, "3A 5F 09 C2 7E 11 B8 40 9D 66 21 F0 C4 88 1B 73 0E 52 AA 97 D4 3C 6F 15 E8 2B 70 91 4D BC 05 F7",
    )

    @Test fun site() = shoot("site") { Sheet { SiteContent("films.example", Lock.SECURE, certificate, null, SiteEntity("https://films.example", location = true, camera = false)) } }

    @Test fun site_open() = shoot("site-open", listOf(Look.LIGHT, Look.LONG)) { Sheet { SiteContent("old.example", Lock.OPEN, null, null, SiteEntity("http://old.example")) } }

    @Test fun menu() = shoot("menu") { Sheet { MenuContent(MenuLook(true, "The river at first light", "films.example", bookmarked = true, textSize = 115), MenuDeeds()) } }

    @Test fun menu_start() = shoot("menu-start", listOf(Look.DARK, Look.LIGHT)) { Sheet { MenuContent(MenuLook(false), MenuDeeds()) } }

    @Test fun held_link() = shoot("held") { Sheet { HeldContent(Held("https://films.example/press-kit.zip", "Press kit (22 MB)"), HeldDeeds(all = {})) } }

    // ---- what goes wrong, what is asked -----------------------------------------------------------

    @Test fun certificate_refused() = shoot("not-safe") {
        TroublePage(Failure("https://films.example/", Trouble.NOT_SAFE, problem = CertProblem.OTHER_SITE), certificate.copy(site = "other.example", names = listOf("other.example"), more = 0), {}, {})
    }

    @Test fun no_answer() = shoot("no-answer") { TroublePage(Failure("https://old.example/", Trouble.NO_ANSWER, "ERR_CONNECTION_REFUSED"), null, {}, {}, {}) }

    @Test fun offline() = shoot("offline", listOf(Look.LIGHT, Look.RTL)) { TroublePage(Failure("https://films.example/", Trouble.OFFLINE), null, {}, {}) }

    @Test fun no_web_view() = shoot("no-web-view", listOf(Look.DARK, Look.LONG)) { NoWebView {} }

    @Test fun ask_use() = shoot("ask-use") {
        Box(Modifier.fillMaxSize()) {
            FakePage()
            Box(Modifier.fillMaxSize().background(Color(0x66000000)).padding(24.dp), contentAlignment = Alignment.Center) { UseCard("https://films.example", setOf(Use.CAMERA, Use.MICROPHONE)) }
        }
    }
}
