package ke.co.kavangi.dannex.ui

import android.content.Intent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.runtime.Composable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.ui.draw.clip
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.computers.ComputerScreen
import ke.co.kavangi.dannex.ui.computers.ComputersScreen
import ke.co.kavangi.dannex.ui.library.LibraryScreen
import ke.co.kavangi.dannex.ui.oneui.FloatingAction
import ke.co.kavangi.dannex.ui.oneui.FloatingNav
import ke.co.kavangi.dannex.ui.oneui.NavItem
import ke.co.kavangi.dannex.ui.pair.PairScreen
import ke.co.kavangi.dannex.ui.phone.AddSeveral
import ke.co.kavangi.dannex.ui.phone.AddSheet
import ke.co.kavangi.dannex.ui.phone.DownloadPage
import ke.co.kavangi.dannex.ui.phone.PhoneNav
import ke.co.kavangi.dannex.ui.phone.PhoneScreen
import ke.co.kavangi.dannex.ui.phone.TorrentScreen
import ke.co.kavangi.dannex.ui.queues.QueueScreen
import ke.co.kavangi.dannex.ui.queues.QueuesScreen
import ke.co.kavangi.dannex.ui.search.ResultScreen
import ke.co.kavangi.dannex.ui.search.SearchScreen
import ke.co.kavangi.dannex.ui.settings.AboutScreen
import ke.co.kavangi.dannex.ui.settings.LicenseTextScreen
import ke.co.kavangi.dannex.ui.settings.LicensesScreen
import ke.co.kavangi.dannex.ui.settings.SettingsScreen
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.transfer.SendScreen

/** Where the app was asked to open (a notification, a pairing link, a shortcut). */
sealed interface Opening {
    data class Download(val id: Long) : Opening
    data class Torrent(val hash: String, val play: Boolean = false) : Opening
    data class Computer(val id: String) : Opening
    data class Pair(val link: String?) : Opening
    data class Tab(val tab: Int) : Opening
    data class Send(val computer: String?) : Opening
    data object Add : Opening

    /** A page, in the Browser tab. */
    data class Page(val url: String) : Opening

    companion object {
        fun of(intent: Intent?): Opening? = when (intent?.action) {
            MainActivity.ACTION_SHOW -> when {
                intent.hasExtra(MainActivity.EXTRA_DOWNLOAD) -> Download(intent.getLongExtra(MainActivity.EXTRA_DOWNLOAD, 0))
                intent.hasExtra(MainActivity.EXTRA_TORRENT) -> Torrent(
                    intent.getStringExtra(MainActivity.EXTRA_TORRENT).orEmpty(),
                    intent.getBooleanExtra(MainActivity.EXTRA_PLAY, false),
                )
                intent.hasExtra(MainActivity.EXTRA_COMPUTER) -> Computer(intent.getStringExtra(MainActivity.EXTRA_COMPUTER).orEmpty())
                else -> Tab(intent.getIntExtra(MainActivity.EXTRA_TAB, 0))
            }
            MainActivity.ACTION_PAIR -> Pair(intent.getStringExtra(MainActivity.EXTRA_LINK))
            MainActivity.ACTION_SEND_FILES -> Send(intent.getStringExtra(MainActivity.EXTRA_COMPUTER))
            MainActivity.ACTION_ADD -> Add
            MainActivity.ACTION_BROWSE -> intent.getStringExtra(MainActivity.EXTRA_LINK)?.let(::Page) ?: Tab(Tabs.BROWSER)
            // A web link of another app, while Dannex opens those (Settings → Browser).
            Intent.ACTION_VIEW -> intent.dataString?.takeIf { ke.co.kavangi.dannex.browser.Address.isWeb(it) }?.let(::Page)
            else -> null
        }
    }
}

/** The routes over the tabs: `kind` or `kind:argument`. */
object Routes {
    fun computer(id: String) = "computer:$id"
    fun pair(link: String? = null) = "pair:${link.orEmpty()}"
    fun torrent(hash: String, play: Boolean = false) = "torrent:$hash:${if (play) 1 else 0}"
    fun result(computer: String, hash: String) = "result:$computer:$hash"
    fun send(computer: String? = null) = "send:${computer.orEmpty()}"
    const val ABOUT = "about"
    const val WELCOME = "welcome"
    const val SETTINGS = "settings"
    fun settings(cat: ke.co.kavangi.dannex.ui.settings.Cat) = "settings:${cat.route}"
    const val LICENSES = "licenses"
    const val QUEUES = "queues"
    fun queue(id: Long) = "queue:$id"
    fun download(id: Long) = "download:$id"
    const val ADD_SEVERAL = "several"
    fun license(name: String) = "license:$name"
}

object Tabs {
    const val PHONE = 0
    const val BROWSER = 1
    const val SEARCH = 2
    const val COMPUTERS = 3
    const val PLAYER = 4

    /** Settings is a screen opened from the side panel, not a tab; an old link to it opens it. */
    const val SETTINGS = 5
}

@Composable
fun AppNav(opening: Opening?, onOpened: () -> Unit) {
    val nav = rememberNavigator()
    var tab by rememberSaveable { mutableIntStateOf(Tabs.PHONE) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var focusDownload by rememberSaveable { mutableStateOf<Long?>(null) }
    var openUrl by rememberSaveable { mutableStateOf<String?>(null) }

    LaunchedEffect(opening) {
        when (val o = opening ?: return@LaunchedEffect) {
            is Opening.Download -> {
                nav.home()
                tab = Tabs.PHONE
                focusDownload = o.id
            }
            is Opening.Torrent -> nav.replaceAll(Routes.torrent(o.hash, o.play))
            is Opening.Computer -> nav.replaceAll(Routes.computer(o.id))
            is Opening.Pair -> nav.replaceAll(Routes.pair(o.link))
            is Opening.Send -> nav.replaceAll(Routes.send(o.computer))
            is Opening.Tab -> if (o.tab == Tabs.SETTINGS) {
                nav.replaceAll(Routes.SETTINGS)
            } else {
                nav.home()
                tab = o.tab
            }
            is Opening.Page -> {
                nav.home()
                tab = Tabs.BROWSER
                openUrl = o.url
            }
            Opening.Add -> {
                nav.home()
                tab = Tabs.PHONE
                adding = true
            }
        }
        onOpened()
    }

    // The first start: the welcome, once, for a phone with nothing on it yet (an app updated from
    // before it, with downloads or a computer, never sees it). Read from the files, not from the
    // settings' defaults, so it never flashes for someone who answered it.
    val g = rememberGraph()
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var welcomeAsked by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (welcomeAsked || opening != null) return@LaunchedEffect
        welcomeAsked = true
        val first = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            !g.settings.current().welcomeDone && g.db.computers().all().isEmpty() && g.db.torrents().all().isEmpty() &&
                g.db.downloads().observe().first().isEmpty()
        }
        if (first) nav.replaceAll(Routes.WELCOME) else if (!g.settings.current().welcomeDone) g.settings.setWelcomeDone()
    }

    /** A web page, in the Browser tab. */
    fun browse(url: String) {
        nav.home()
        tab = Tabs.BROWSER
        openUrl = url
    }

    Box(Modifier.fillMaxSize().background(Ddm.colors.page)) {
        NavDisplay(nav) { route ->
            val kind = route.substringBefore(':')
            val arg = route.substringAfter(':', "")
            when (kind) {
                Navigator.HOME -> MainTabs(
                    tab = tab,
                    onTab = { tab = it },
                    onAdd = { adding = true },
                    focusDownload = focusDownload,
                    onFocused = { focusDownload = null },
                    openUrl = openUrl,
                    onUrlOpened = { openUrl = null },
                    openPage = ::browse,
                    nav = nav,
                )
                "computer" -> ComputerScreen(id = arg, onBack = { nav.back() }, openPair = { nav.replaceAll(Routes.pair()) },
                    openSend = { nav.open(Routes.send(arg)) })
                "pair" -> PairScreen(
                    link = arg.ifEmpty { null },
                    onBack = { nav.back() },
                    onPaired = { id ->
                        tab = Tabs.COMPUTERS
                        nav.replaceAll(Routes.computer(id))
                    },
                )
                "torrent" -> TorrentScreen(hash = arg.substringBefore(':'), autoplay = arg.endsWith(":1"), onBack = { nav.back() })
                "result" -> ResultScreen(
                    computer = arg.substringBefore(':'),
                    hash = arg.substringAfter(':'),
                    onBack = { nav.back() },
                    openTorrent = { hash, play -> nav.open(Routes.torrent(hash, play)) },
                )
                "send" -> SendScreen(computer = arg.ifEmpty { null }, onBack = { nav.back() }, openPair = { nav.open(Routes.pair()) })
                Routes.SETTINGS -> {
                    val settingsNav = ke.co.kavangi.dannex.ui.settings.SettingsNav(
                        openPair = { nav.open(Routes.pair()) },
                        openComputer = { nav.open(Routes.computer(it)) },
                        openAbout = { nav.open(Routes.ABOUT) },
                        openLicenses = { nav.open(Routes.LICENSES) },
                        openCat = { nav.open(Routes.settings(it)) },
                        openQueues = { nav.open(Routes.QUEUES) },
                    )
                    // settings is the main page, settings:<group> one group's page.
                    val cat = ke.co.kavangi.dannex.ui.settings.Cat.of(arg)
                    if (cat == null) SettingsScreen(settingsNav, onBack = { nav.back() })
                    else ke.co.kavangi.dannex.ui.settings.SettingsCategoryScreen(cat, settingsNav, onBack = { nav.back() })
                }
                Routes.WELCOME -> ke.co.kavangi.dannex.ui.pair.WelcomeScreen(
                    onPair = {
                        scope.launch { g.settings.setWelcomeDone() }
                        nav.replaceAll(Routes.pair())
                    },
                    onSkip = {
                        scope.launch { g.settings.setWelcomeDone() }
                        nav.home()
                    },
                )
                Routes.ABOUT -> AboutScreen(
                    onBack = { nav.back() },
                    openLicenses = { nav.open(Routes.LICENSES) },
                    openText = { nav.open(Routes.license(it)) },
                )
                Routes.LICENSES -> LicensesScreen(onBack = { nav.back() }, openText = { nav.open(Routes.license(it)) })
                Routes.QUEUES -> QueuesScreen(onBack = { nav.back() }, openQueue = { nav.open(Routes.queue(it)) })
                "queue" -> QueueScreen(id = arg.toLongOrNull() ?: 0, onBack = { nav.back() }, openDownload = { nav.open(Routes.download(it)) })
                "download" -> DownloadPage(id = arg.toLongOrNull() ?: 0, onBack = { nav.back() }, openPage = ::browse)
                Routes.ADD_SEVERAL -> AddSeveral(onBack = { nav.back() })
                "license" -> LicenseTextScreen(license = arg, onBack = { nav.back() })
                else -> nav.home()
            }
        }
        if (adding) {
            AddSheet(
                onDismiss = { adding = false },
                openTorrent = { nav.open(Routes.torrent(it)) },
                initialTarget = null,
                openSend = { nav.open(Routes.send()) },
                openSeveral = { nav.open(Routes.ADD_SEVERAL) },
            )
        }
    }
}

@Composable
private fun MainTabs(
    tab: Int,
    onTab: (Int) -> Unit,
    onAdd: () -> Unit,
    focusDownload: Long?,
    onFocused: () -> Unit,
    openUrl: String?,
    onUrlOpened: () -> Unit,
    openPage: (String) -> Unit,
    nav: Navigator,
) {
    val holder = rememberSaveableStateHolder()
    val width = windowWidth()
    val paired = rememberGraph().computers.list.collectAsStateWithLifecycle().value.isNotEmpty()
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val drawer = androidx.compose.material3.rememberDrawerState(androidx.compose.material3.DrawerValue.Closed)
    // Back closes the side panel first (and only it).
    androidx.activity.compose.BackHandler(enabled = drawer.isOpen) { scope.launch { drawer.close() } }
    val items = mainTabs()
    fun closeThen(f: () -> Unit) {
        scope.launch { drawer.close() }
        f()
    }
    val panel: @Composable () -> Unit = {
        SidePanel(
            items = items,
            selected = tab,
            onTab = { closeThen { onTab(it) } },
            openSettings = { closeThen { nav.open(Routes.SETTINGS) } },
            openPair = { closeThen { nav.open(Routes.pair()) } },
            openSend = { closeThen { nav.open(Routes.send()) } },
            openAbout = { closeThen { nav.open(Routes.ABOUT) } },
            openQueues = { closeThen { nav.open(Routes.QUEUES) } },
            onAdd = { closeThen(onAdd) },
            withTabBar = width == Width.COMPACT,
        )
    }
    val content: @Composable () -> Unit = {
        AnimatedContent(
            targetState = tab,
            transitionSpec = { fadeIn(tween(150)) togetherWith fadeOut(tween(110)) },
            label = "tabs",
        ) { t ->
            holder.SaveableStateProvider(t) {
                when (t) {
                    Tabs.PHONE -> PhoneScreen(
                        focus = focusDownload, onFocused = onFocused,
                        nav = PhoneNav(
                            torrent = { nav.open(Routes.torrent(it)) }, add = onAdd, addSeveral = { nav.open(Routes.ADD_SEVERAL) },
                            settings = { nav.open(Routes.SETTINGS) }, pair = { nav.open(Routes.pair()) }, queues = { nav.open(Routes.QUEUES) },
                            download = { nav.open(Routes.download(it)) }, page = openPage,
                        ),
                    )
                    Tabs.BROWSER -> ke.co.kavangi.dannex.ui.browser.BrowserScreen(
                        openUrl = openUrl, onOpened = onUrlOpened,
                        to = ke.co.kavangi.dannex.ui.browser.BrowserWays(
                            downloads = { onTab(Tabs.PHONE) },
                            settings = { nav.open(Routes.settings(ke.co.kavangi.dannex.ui.settings.Cat.BROWSER)) },
                            torrent = { nav.open(Routes.torrent(it)) },
                        ),
                    )
                    Tabs.SEARCH -> SearchWithResult(width, nav)
                    Tabs.COMPUTERS -> ComputersScreen(
                        openComputer = { nav.open(Routes.computer(it)) }, openPair = { nav.open(Routes.pair()) },
                        openSend = { nav.open(Routes.send()) },
                    )
                    else -> LibraryScreen(openTorrent = { nav.open(Routes.torrent(it)) })
                }
            }
        }
    }
    if (width == Width.COMPACT) {
        // Phones: the tab bar low on the screen, the side panel from the top left.
        androidx.compose.material3.ModalNavigationDrawer(
            drawerState = drawer,
            gesturesEnabled = drawer.isOpen,
            // The page behind dimmed well: the panel reads as a layer over it, not beside it.
            scrimColor = androidx.compose.ui.graphics.Color.Black.copy(alpha = 0.6f),
            drawerContent = {
                androidx.compose.material3.ModalDrawerSheet(
                    drawerShape = androidx.compose.foundation.shape.RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp),
                    drawerContainerColor = Ddm.colors.card,
                    windowInsets = androidx.compose.foundation.layout.WindowInsets(0, 0, 0, 0),
                ) { panel() }
            },
        ) {
            val barHidden = androidx.compose.runtime.remember { mutableStateOf(false) }
            ProvidePanel(open = { scope.launch { drawer.open() } }) {
                androidx.compose.runtime.CompositionLocalProvider(LocalTabBarHidden provides barHidden) {
                Box(Modifier.fillMaxSize()) {
                    content()
                    androidx.compose.animation.AnimatedVisibility(
                        visible = !barHidden.value,
                        enter = androidx.compose.animation.fadeIn() + androidx.compose.animation.slideInVertically { it / 2 },
                        exit = androidx.compose.animation.fadeOut() + androidx.compose.animation.slideOutVertically { it / 2 },
                        modifier = Modifier.align(Alignment.BottomCenter),
                    ) {
                    FloatingNav(
                        items = items,
                        selected = tab,
                        onSelect = onTab,
                        modifier = Modifier.align(Alignment.BottomCenter),
                        action = when (tab) {
                            Tabs.PHONE -> {
                                { FloatingAction(Icons.Rounded.Add, stringResource(R.string.action_add_download), onAdd) }
                            }
                            // Sending files needs a computer: none paired, no button (the tab says to pair).
                            Tabs.COMPUTERS -> if (paired) {
                                { FloatingAction(Icons.Rounded.UploadFile, stringResource(R.string.action_send_files), { nav.open(Routes.send()) }) }
                            } else {
                                null
                            }
                            else -> null
                        },
                    )
                    }
                }
                }
            }
        }
    } else {
        // Tablets, unfolded phones, landscape: the side panel stays; no bar at the bottom. The
        // side insets (a cutout, three-button navigation at the side) are kept clear.
        androidx.compose.foundation.layout.Row(
            Modifier.fillMaxSize().windowInsetsPadding(
                androidx.compose.foundation.layout.WindowInsets.safeDrawing.only(androidx.compose.foundation.layout.WindowInsetsSides.Horizontal),
            ),
        ) {
            panel()
            Box(Modifier.weight(1f).fillMaxHeight()) {
                ProvidePanel(open = null) { content() }
            }
        }
    }
}

/** Search, and on wide screens the chosen result beside the list (One UI's list and detail). */
@Composable
private fun SearchWithResult(width: Width, nav: Navigator) {
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    val wide = width == Width.EXPANDED
    androidx.compose.foundation.layout.Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).fillMaxSize()) {
            SearchScreen(
                openResult = { c, h -> if (wide) open = "$c:$h" else nav.open(Routes.result(c, h)) },
                openTorrent = { h, play -> nav.open(Routes.torrent(h, play)) },
                openPair = { nav.open(Routes.pair()) },
            )
        }
        val shown = open
        if (wide && shown != null) {
            Box(
                Modifier.width(440.dp).fillMaxHeight()
                    .padding(top = 12.dp, end = 12.dp, bottom = 12.dp)
                    .clip(ke.co.kavangi.dannex.ui.theme.CardShape),
            ) {
                androidx.compose.runtime.key(shown) {
                    ResultScreen(
                        computer = shown.substringBefore(':'),
                        hash = shown.substringAfter(':'),
                        onBack = { open = null },
                        openTorrent = { hash, play -> nav.open(Routes.torrent(hash, play)) },
                    )
                }
            }
        }
    }
}

/** The app's tabs, in the order of its bar. */
@Composable
internal fun mainTabs(): List<NavItem> = listOf(
    NavItem(stringResource(R.string.tab_phone), Icons.Outlined.Download, Icons.Rounded.Download, "tab-phone"),
    NavItem(stringResource(R.string.tab_browser), Icons.Outlined.Public, Icons.Rounded.Public, "tab-browser"),
    NavItem(stringResource(R.string.tab_search), Icons.Outlined.Search, Icons.Rounded.Search, "tab-search"),
    NavItem(stringResource(R.string.tab_computers), Icons.Outlined.Computer, Icons.Rounded.Computer, "tab-computers"),
    NavItem(stringResource(R.string.tab_player), Icons.Outlined.PlayCircle, Icons.Rounded.PlayCircle, "tab-player"),
)
