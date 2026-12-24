package ke.co.kavangi.dannex.ui.browser

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.AskFiles
import ke.co.kavangi.dannex.browser.AskHeld
import ke.co.kavangi.dannex.browser.AskLeave
import ke.co.kavangi.dannex.browser.AskMagnet
import ke.co.kavangi.dannex.browser.AskPage
import ke.co.kavangi.dannex.browser.AskSave
import ke.co.kavangi.dannex.browser.AskSignIn
import ke.co.kavangi.dannex.browser.AskUse
import ke.co.kavangi.dannex.browser.BookmarkEntity
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.Find
import ke.co.kavangi.dannex.browser.Held
import ke.co.kavangi.dannex.browser.Recognise
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.browser.Trouble
import ke.co.kavangi.dannex.browser.allowFiles
import ke.co.kavangi.dannex.browser.certificate
import ke.co.kavangi.dannex.browser.offered
import ke.co.kavangi.dannex.browser.pageRef
import ke.co.kavangi.dannex.browser.pending
import ke.co.kavangi.dannex.browser.print
import ke.co.kavangi.dannex.browser.settle
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.ui.LocalTabBarHidden
import ke.co.kavangi.dannex.ui.Width
import ke.co.kavangi.dannex.ui.oneui.FloatingBarSpace
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.SnackState
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.VideoSheet
import ke.co.kavangi.dannex.ui.windowWidth
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageRef
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A page of the browser's own over the web page. */
private enum class Over { ADDRESS, TABS, BOOKMARKS, HISTORY }

/** A sheet of the browser's own. */
private enum class Shown { MENU, FINDS, SHIELD, SITE }

/** Where the browser leads in the rest of the app. */
class BrowserWays(
    val downloads: () -> Unit = {},
    val settings: () -> Unit = {},
    val torrent: (hash: String) -> Unit = {},
)

/**
 * The Browser tab: pages opened in Dannex itself, so what they hold can be saved. [openUrl] is an
 * address another part of the app asked to open ([onOpened] once it has been taken). The pages
 * live in the app's [Browser], not here: leaving this screen and coming back loses nothing.
 */
@Composable
fun BrowserScreen(openUrl: String? = null, onOpened: () -> Unit = {}, to: BrowserWays = BrowserWays()) {
    val g = rememberGraph()
    val b = g.browser
    b.dark = Ddm.colors.dark
    val context = LocalContext.current
    val res = LocalResources.current
    val scope = rememberCoroutineScope()
    val snacks = rememberSnackState()
    var over by rememberSaveable { mutableStateOf<Over?>(null) }
    var shown by rememberSaveable { mutableStateOf<Shown?>(null) }
    // Held down, "every file like this one": the finds open with these ticked.
    var group by remember { mutableStateOf(Group.ALL) }
    var tickAll by remember { mutableStateOf(false) }
    // Videos and streams wait here for their own sheet, one after another.
    val videos = remember { mutableStateListOf<Pair<PageRef, PageMedia?>>() }

    LaunchedEffect(openUrl, b.ready) {
        if (openUrl != null && b.ready) {
            over = null
            shown = null
            b.open(openUrl)
            onOpened()
        }
    }
    val t = b.current
    val barHidden = LocalTabBarHidden.current
    val hide = t != null && (!t.isStart || over != null)
    SideEffect { barHidden?.value = hide }
    DisposableEffect(Unit) { onDispose { barHidden?.value = false } }
    if (t == null) return
    val s by b.settings.flow.collectAsStateWithLifecycle()
    LaunchedEffect(s.textSize, s.darkPages) { b.settle() }
    Said(b, res, snacks)

    val seeAll = res.getString(R.string.action_see_all)
    fun openIn(url: String, into: Into) {
        over = null
        shown = null
        if (!Address.isWeb(url)) return
        when (into) {
            Into.HERE -> b.go(t, url)
            Into.TAB -> b.open(url, isPrivate = t.isPrivate, behind = !t.isStart, from = t)
            Into.PRIVATE -> b.open(url, isPrivate = true, from = t)
        }
    }

    fun added(a: Added) = when (a) {
        is Added.New -> snacks.show(res.getString(R.string.sent_phone), seeAll, to.downloads)
        is Added.Existing -> snacks.show(res.getString(R.string.sent_phone_existing), seeAll, to.downloads)
        is Added.Skipped -> snacks.show(res.getString(R.string.name_taken_skipped, a.name))
        is Added.NameTaken -> Unit
    }

    fun one(f: Find) {
        shown = null
        if (f.kind == PageMedia.Kind.STREAM) videos += b.pageRef(t) to f.media(t.title.ifBlank { null })
        else b.ask(AskSave(t, b.pending(t, f.url, f.name, f.mime, f.size, f.headers)))
    }

    fun save(finds: List<Find>) {
        shown = null
        val (streams, files) = finds.partition { it.kind == PageMedia.Kind.STREAM }
        streams.forEach { videos += b.pageRef(t) to it.media(t.title.ifBlank { null }) }
        if (files.isEmpty()) return
        val list = files.map { b.pending(t, it.url, it.name, it.mime, it.size, it.headers) }
        g.scope.launch {
            val n = saveAll(g, list)
            withContext(Dispatchers.Main) {
                if (n == 0) snacks.show(res.getString(R.string.browser_save_failed)) else snacks.show(res.getQuantityString(R.plurals.browser_added, n, Formats(g.context).count(n.toLong())), seeAll, to.downloads)
            }
        }
    }

    val marked by remember(b) { b.db.bookmarks().observe() }.collectAsStateWithLifecycle(emptyList())
    val mark = marked.firstOrNull { Address.samePage(it.url, t.url) }
    val shieldState by b.shield.state.collectAsStateWithLifecycle()
    val sites by b.sites.all.collectAsStateWithLifecycle()
    val here = remember(sites, t.url, t.loading, shown) { b.sites.of(Address.site(t.url), t.isPrivate) }
    val video = remember(t.url) { VideoPages.isVideoPage(t.url) }
    val look = BarLook(
        shown = if (t.isStart) "" else Address.shown(t.url), lock = t.lock, loading = t.loading, progress = t.progress, isPrivate = t.isPrivate,
        back = true, forward = t.canGoForward, finds = if (t.failure == null) t.finds.offered(video, t.pieces) else 0, tabs = b.tabs.count { it.isPrivate == t.isPrivate },
        stopped = if (s.shield && shieldState == Shield.State.UP && !here.shieldDown) (if (t.failure == null) t.stopped else 0) else null,
    )
    fun tabs() {
        b.take(t)
        over = Over.TABS
    }
    val deeds = BarDeeds(
        address = { over = Over.ADDRESS }, site = { shown = Shown.SITE }, shield = { shown = Shown.SHIELD }, reload = { b.reload(t) }, stop = { b.stop(t) },
        back = { b.back(t) }, forward = { b.forward(t) },
        finds = {
            group = Group.ALL
            tickAll = false
            shown = Shown.FINDS
        },
        tabs = ::tabs, newTab = { b.open(isPrivate = t.isPrivate) }, menu = { shown = Shown.MENU },
    )

    BackHandler(enabled = over == null && (!t.isStart || b.whole != null)) { b.back(t) }
    BackHandler(enabled = over != null) { over = null }

    Box(Modifier.fillMaxSize()) {
        if (b.noWebView && !t.isStart) {
            NoWebView { b.reload(t) }
        } else if (t.isStart) {
            StartPage(
                b, t,
                StartDeeds(
                    address = { over = Over.ADDRESS }, open = { b.go(t, it) }, hold = { b.ask(AskHeld(t, Held(link = it.url, text = it.title))) },
                    resume = { id -> b.tabs.firstOrNull { it.id == id }?.let(b::select) }, bookmarks = { over = Over.BOOKMARKS }, shield = { shown = Shown.SHIELD },
                    tabs = { over = Over.TABS }, newTab = { b.open(isPrivate = t.isPrivate) }, menu = { shown = Shown.MENU },
                ),
            )
        } else {
            PageView(b, t, look, deeds, covered = over != null)
        }
        when (over) {
            Over.ADDRESS -> AddressPage(b, t) { over = null }
            Over.TABS -> TabsPage(b) { over = null }
            Over.BOOKMARKS -> BookmarksPage(b, ::openIn) { over = null }
            Over.HISTORY -> HistoryPage(b, ::openIn) { over = null }
            null -> Unit
        }
        SnackHost(
            snacks, Modifier.align(Alignment.BottomCenter),
            above = if (windowWidth() != Width.COMPACT) 8.dp else if (over == Over.TABS) 90.dp else if (over != null) 8.dp else if (t.isStart) FloatingBarSpace else BottomBarHeight + BottomBarGap + 8.dp,
        )
    }

    when (shown) {
        Shown.MENU -> Sheet({ shown = null }) {
            MenuContent(
                MenuLook(!t.isStart, t.title, Address.shown(t.url), mark != null, here.desktop, b.sizeFor(t)),
                MenuDeeds(
                    share = {
                        shown = null
                        share(context, t.url, t.title)
                    },
                    bookmark = {
                        shown = null
                        scope.launch { keepOrDrop(b, t, mark, res, snacks) }
                    },
                    find = {
                        shown = null
                        b.find(t, "")
                    },
                    print = {
                        shown = null
                        if (!b.print(t, context)) snacks.show(res.getString(R.string.browser_print_failed))
                    },
                    desktop = {
                        shown = null
                        b.desktop(t, it)
                    },
                    textSize = { b.textSize(t, if (it == s.textSize) 0 else it) },
                    newTab = {
                        shown = null
                        b.open()
                    },
                    newPrivate = {
                        shown = null
                        b.open(isPrivate = true)
                    },
                    bookmarks = {
                        shown = null
                        over = Over.BOOKMARKS
                    },
                    history = {
                        shown = null
                        over = Over.HISTORY
                    },
                    start = {
                        shown = null
                        b.open(isPrivate = t.isPrivate)
                    },
                    downloads = {
                        shown = null
                        to.downloads()
                    },
                    settings = {
                        shown = null
                        to.settings()
                    },
                ),
            )
        }
        Shown.FINDS -> FindsSheet(
            b, t, group, tickAll, onSave = ::save, onOne = ::one,
            onVideo = {
                shown = null
                videos += b.pageRef(t) to null
            },
        ) { shown = null }
        Shown.SHIELD -> ShieldSheet(
            b, t,
            openSettings = {
                shown = null
                to.settings()
            },
        ) { shown = null }
        Shown.SITE -> SiteSheet(
            b, t,
            openElsewhere = {
                shown = null
                elsewhere(context, t.url, res.getString(R.string.browser_open_elsewhere), snacks, res.getString(R.string.browser_no_app))
            },
        ) { shown = null }
        null -> Unit
    }

    videos.firstOrNull()?.let { (page, media) -> VideoSheet(page, media) { videos.removeAt(0) } }
    b.whole?.let { WholeVideo(b, it) }

    // What the pages ask, one after another; what a page in another tab asks waits for it.
    when (val ask = b.asks.firstOrNull { it.tab == null || it.tab === t }) {
        is AskSave -> SaveSheet(b, ask, emptyList(), ::added)
        is AskUse -> UseDialog(b, ask)
        is AskLeave -> LeaveDialog(b, ask)
        is AskMagnet -> MagnetDialog(b, ask) { link ->
            scope.launch { g.torrents.addMagnet(link)?.let(to.torrent) ?: snacks.show(res.getString(R.string.browser_magnet_bad)) }
        }
        is AskPage -> PageDialog(b, ask)
        is AskSignIn -> SignInDialog(b, ask)
        is AskFiles -> FilesAsk(b, ask)
        is AskHeld -> Sheet({ b.dismiss(ask) }) {
            val kind = ask.held.link?.let { Recognise.kind(it) }
            HeldContent(
                ask.held,
                HeldDeeds(
                    open = { url, into ->
                        b.dismiss(ask)
                        openIn(url, into)
                    },
                    save = {
                        b.dismiss(ask)
                        b.ask(AskSave(t, b.pending(t, it)))
                    },
                    copy = {
                        b.dismiss(ask)
                        copy(context, it)
                        // From Android 13 the phone says it itself.
                        if (Build.VERSION.SDK_INT < 33) snacks.show(res.getString(R.string.browser_copied))
                    },
                    share = {
                        b.dismiss(ask)
                        share(context, it, ask.held.text.orEmpty())
                    },
                    all = if (t.isStart || (ask.held.link != null && kind == null)) {
                        null
                    } else {
                        {
                            b.dismiss(ask)
                            group = Group.entries.last { kind == null && it == Group.PICTURES || kind != null && kind in it.kinds }
                            tickAll = kind != null
                            shown = Shown.FINDS
                        }
                    },
                ),
            )
        }
        null -> Unit
    }
}

/** A web page with the bars over it, and what is said in its place when it doesn't open. */
@Composable
private fun PageView(b: Browser, t: Tab, look: BarLook, deeds: BarDeeds, covered: Boolean) {
    val place = remember { BarsPlace() }
    val slim = windowWidth() != Width.COMPACT
    val finding = t.finding
    PageFrame(
        b, t, place, keep = finding != null || t.failure != null, covered = covered,
        top = {
            when {
                finding != null -> FindBar(finding, t.isPrivate, { b.find(t, it) }, { b.findNext(t, it) }, { b.find(t, null) })
                slim -> SlimBar(look, deeds)
                else -> TopBar(look, deeds)
            }
        },
        bottom = if (slim) null else ({ BottomBar(look, deeds) }),
    ) {
        t.failure?.let { f ->
            TroublePage(
                f, remember(f) { b.certificate(t) }, onAgain = { b.reload(t) }, onBack = { b.back(t) },
                onPlain = if (f.why == Trouble.NO_ANSWER && t.guessed == f.url) ({ b.tryOpen(t) }) else null,
            )
        }
        if ((t.heldWindow || t.heldFile) && t.failure == null) {
            val files = !t.heldWindow
            HeldLine(files, { if (files) b.allowFiles(t) else b.allowWindows(t) }, Modifier.align(Alignment.TopCenter).padding(top = TopBarHeight))
        }
    }
}

/** Says what the browser did, in the screen's messages. */
@Composable
private fun Said(b: Browser, res: android.content.res.Resources, snacks: SnackState) {
    val said = b.say
    val fmt = rememberFormats()
    LaunchedEffect(said) {
        if (said == null) return@LaunchedEffect
        val n = said.about.toIntOrNull() ?: 0
        val text = when (said.what) {
            Browser.Said.What.CLOSED -> res.getString(R.string.browser_tab_closed, said.about.take(60))
            Browser.Said.What.CLOSED_ALL -> res.getQuantityString(R.plurals.browser_tabs_closed, n, fmt.count(n.toLong()))
            Browser.Said.What.NO_APP -> res.getString(R.string.browser_no_app)
            Browser.Said.What.NOTHING_THERE -> res.getString(R.string.browser_no_pictures)
            Browser.Said.What.BROKEN_FILE -> res.getString(R.string.browser_save_broken)
            Browser.Said.What.OPENED_BEHIND -> res.getString(R.string.browser_opened_behind)
        }
        snacks.show(text, said.undo?.let { res.getString(if (said.what == Browser.Said.What.OPENED_BEHIND) R.string.browser_go_there else R.string.action_undo) }, said.undo)
        b.say = null
    }
}

/** Keeps the page as a bookmark, or takes it out again; either can be undone. */
private suspend fun keepOrDrop(b: Browser, t: Tab, had: BookmarkEntity?, res: android.content.res.Resources, snacks: SnackState) {
    val dao = b.db.bookmarks()
    val undo = res.getString(R.string.action_undo)
    if (had != null) {
        val gone = dao.remove(had.id)
        snacks.show(res.getString(R.string.browser_bookmark_removed), undo) { b.later { dao.putAll(gone) } }
    } else {
        val id = dao.insert(BookmarkEntity(title = t.title.ifBlank { Address.shown(t.url) }, url = t.url, position = dao.nextPlace(0), addedAt = System.currentTimeMillis()))
        snacks.show(res.getString(R.string.browser_bookmark_added), undo) { b.later { dao.delete(listOf(id)) } }
    }
}

private fun copy(context: Context, text: String) {
    runCatching { context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.app_name), text)) }
}

private fun share(context: Context, url: String, title: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
    if (title.isNotBlank()) send.putExtra(Intent.EXTRA_SUBJECT, title)
    runCatching { context.startActivity(Intent.createChooser(send, null)) }
}

/** The page in another browser; Dannex itself isn't among the choices. */
private fun elsewhere(context: Context, url: String, title: String, snacks: SnackState, none: String) {
    val view = Intent(Intent.ACTION_VIEW, url.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)
    val chooser = Intent.createChooser(view, title)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
        chooser.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(context, MainActivity::class.java), ComponentName(context, "${context.packageName}.OpensLinks")))
    }
    if (runCatching { context.startActivity(chooser) }.isFailure) snacks.show(none)
}
