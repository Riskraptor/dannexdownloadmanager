package ke.co.kavangi.dannex.ui.shots

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SelectAll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Look as Answer
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.oneui.ActionCapsule
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.DetailsPane
import ke.co.kavangi.dannex.ui.oneui.FloatingAction
import ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace
import ke.co.kavangi.dannex.ui.oneui.FloatingNav
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.NavItem
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.phone.AddSeveralPage
import ke.co.kavangi.dannex.ui.phone.DownloadActs
import ke.co.kavangi.dannex.ui.phone.DownloadDetails
import ke.co.kavangi.dannex.ui.phone.DownloadFacts
import ke.co.kavangi.dannex.ui.phone.DownloadMenu
import ke.co.kavangi.dannex.ui.phone.DownloadRow
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.Found
import ke.co.kavangi.dannex.ui.phone.ListChips
import ke.co.kavangi.dannex.ui.phone.ListEmpty
import ke.co.kavangi.dannex.ui.phone.ListSearch
import ke.co.kavangi.dannex.ui.phone.LocalPictures
import ke.co.kavangi.dannex.ui.phone.NowPanel
import ke.co.kavangi.dannex.ui.phone.PhoneUi
import ke.co.kavangi.dannex.ui.phone.Pictures
import ke.co.kavangi.dannex.ui.phone.SortRows
import ke.co.kavangi.dannex.ui.phone.TorrentRow
import ke.co.kavangi.dannex.ui.phone.byDay
import ke.co.kavangi.dannex.ui.phone.counts
import ke.co.kavangi.dannex.ui.phone.downloadLine
import ke.co.kavangi.dannex.ui.phone.matches
import ke.co.kavangi.dannex.ui.phone.selectionActions
import ke.co.kavangi.dannex.ui.phone.sortHeading
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The Downloads page and all that opens from it: the list, a download's page and sheet, Add several. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class DownloadsShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    private val acts = DownloadActs({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, { false }, {}, {})

    /** The made-up films' and photos' own pictures. */
    private val pictures = object : Pictures {
        override fun known(d: DownloadEntity, px: Int): ImageBitmap? = FakeQueues.picture(d, px)
        override suspend fun of(context: Context, d: DownloadEntity, px: Int): ImageBitmap? = known(d, px)
    }

    @Composable
    private fun Tabs(action: Boolean = true) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            FloatingNav(
                items = listOf(
                    NavItem(stringResource(R.string.tab_phone), Icons.Outlined.Download, Icons.Rounded.Download, "p"),
                    NavItem(stringResource(R.string.tab_browser), Icons.Outlined.Language, Icons.Rounded.Language, "b"),
                    NavItem(stringResource(R.string.tab_search), Icons.Outlined.Search, Icons.Rounded.Search, "s"),
                    NavItem(stringResource(R.string.tab_computers), Icons.Outlined.Computer, Icons.Rounded.Computer, "c"),
                    NavItem(stringResource(R.string.tab_player), Icons.Outlined.PlayCircle, Icons.Rounded.PlayCircle, "l"),
                ),
                selected = 0,
                onSelect = {},
                action = if (action) ({ FloatingAction(Icons.Rounded.Add, "Add", {}) }) else null,
            )
        }
    }

    /** The words of a failure as the app has them (the real ones are asked of the running app). */
    @Composable
    private fun problems(): (String?) -> String {
        val res = LocalResources.current
        return { code -> res.getString(if (code == Problem.GONE.code) R.string.problem_gone else R.string.problem_network) }
    }

    @Composable
    private fun List(ui: PhoneUi, searching: Boolean = false, ticked: Set<String> = emptySet()) {
        val fmt = rememberFormats()
        val context = LocalContext.current
        val problem = problems()
        val rest = FakeQueues.next.words(context, fmt, FakeQueues.now)
        CompositionLocalProvider(LocalPictures provides pictures) {
            LargeTitleScreen(
                title = if (ticked.isEmpty()) stringResource(R.string.phone_title) else pluralStringResource(R.plurals.selected_count, ticked.size, ticked.size),
                subtitle = null,
                subScreen = false,
                navigation = if (ticked.isNotEmpty()) ({ ActionIcon(Icons.Rounded.Close, "x") {} }) else null,
                actions = {
                    if (ticked.isNotEmpty()) {
                        ActionIcon(Icons.Rounded.SelectAll, "x") {}
                    } else {
                        if (!searching) ActionIcon(Icons.Rounded.Search, "x") {}
                        ActionIcon(Icons.Rounded.MoreVert, "x") {}
                    }
                },
                bottomSpace = FloatingBarActionSpace,
            ) {
                if (searching) item { ListSearch(ui.query, {}, {}, focused = false) } else item { NowPanel(ui, fmt, {}, {}) }
                item { ListChips(ui, {}, {}) }
                if (ui.entries.isEmpty()) item { ListEmpty(ui) {} }
                val groups = if (ui.sort == ListSort.ADDED) byDay(ui.entries, FakeQueues.now) else listOf(-1 to ui.entries)
                groups.forEach { (day, group) ->
                    item {
                        SectionHeader(
                            when (day) {
                                -1 -> sortHeading(ui.sort)
                                0 -> stringResource(R.string.day_today)
                                1 -> stringResource(R.string.day_yesterday)
                                else -> stringResource(R.string.day_earlier)
                            },
                        )
                    }
                    itemsIndexed(group) { i, e ->
                        val on = e.key in ticked
                        CardSegment(i, group.size) {
                            Box(
                                Modifier.fillMaxWidth().background(if (on) Ddm.colors.accentSoft else Color.Transparent)
                                    .padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
                            ) {
                                when (e) {
                                    is Entry.Download -> DownloadRow(e, fmt, problem, on, if (e.d.computerId != null) "Studio PC" else null, queue = rest) {}
                                    is Entry.Torrent -> TorrentRow(e, fmt, on) {}
                                }
                            }
                        }
                    }
                }
            }
        }
        if (ticked.isEmpty()) {
            Tabs()
        } else {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
                ActionCapsule(selectionActions(ui.entries.filter { it.key in ticked }, {}, {}, {}, {}, {}, {}))
            }
        }
    }

    @Test fun downloads() = rule.shoot("queues", "downloads") { List(FakeQueues.ui()) }

    @Test fun downloads_low_space() = rule.shoot("queues", "downloads-low-space", looks = listOf(Look.DARK, Look.LONG)) { List(FakeQueues.ui().copy(lowSpace = 730L shl 20)) }

    @Test fun downloads_night_waits() = rule.shoot("queues", "downloads-night-waits") {
        List(FakeQueues.ui(FakeQueues.downloads.filter { it.finished || (it as? Entry.Download)?.d?.error == Hold.SCHEDULE.code }))
    }

    @Test fun downloads_all_done() = rule.shoot("queues", "downloads-all-done", looks = listOf(Look.DARK, Look.LIGHT)) { List(FakeQueues.ui(FakeQueues.downloads.filter { it.finished })) }

    @Test fun downloads_search() = rule.shoot("queues", "downloads-search", looks = listOf(Look.LIGHT, Look.RTL)) {
        val found = FakeQueues.downloads.filter { matches(it, "bl 4k") }
        List(FakeQueues.ui().copy(entries = found, query = "bl 4k", counts = counts(FakeQueues.downloads, "bl 4k")), searching = true)
    }

    @Test fun downloads_search_nothing() = rule.shoot("queues", "downloads-search-nothing", looks = listOf(Look.DARK, Look.LONG)) {
        List(FakeQueues.ui().copy(entries = emptyList(), query = "zeppelin", counts = counts(FakeQueues.downloads, "zeppelin")), searching = true)
    }

    @Test fun downloads_by_size() = rule.shoot("queues", "downloads-by-size", looks = listOf(Look.LIGHT)) {
        List(FakeQueues.ui().copy(entries = FakeQueues.downloads.sortedByDescending { it.size }, sort = ListSort.SIZE))
    }

    @Test fun downloads_selected() = rule.shoot("queues", "downloads-selected", looks = listOf(Look.DARK, Look.LIGHT, Look.LONG)) { List(FakeQueues.ui(), ticked = setOf("d3", "d4")) }

    @Composable
    private fun Page(e: Entry.Download, speeds: List<Long> = emptyList(), queue: String? = "Night") {
        val fmt = rememberFormats()
        val rest = stringResource(R.string.queue_starts_at, fmt.timeOfDay(60))
        CompositionLocalProvider(LocalPictures provides pictures) {
            LargeTitleScreen(
                title = stringResource(R.string.download_page_title), navigation = { BackButton {} }, actions = { ActionIcon(Icons.Rounded.MoreVert, "x") {} },
            ) {
                item { Column { DownloadDetails(e, fmt, facts(e, speeds, queue, rest), acts) {} } }
            }
        }
    }

    @Composable
    private fun facts(e: Entry.Download, speeds: List<Long>, queue: String?, rest: String) =
        DownloadFacts(downloadLine(e, rememberFormats(), problems(), rest), queue, rest.takeIf { queue != null }, if (e.d.computerId != null) "Studio PC" else null, speeds = speeds)

    @Test fun download_running() = rule.shoot("queues", "download-running") { Page(FakeQueues.film, FakeQueues.speeds, queue = null) }

    @Test fun download_waiting() = rule.shoot("queues", "download-waiting", looks = listOf(Look.DARK, Look.LONG)) { Page(FakeQueues.of(3)) }

    @Test fun download_failed() = rule.shoot("queues", "download-failed", looks = listOf(Look.LIGHT, Look.RTL)) { Page(FakeQueues.of(5), queue = null) }

    @Test fun download_done() = rule.shoot("queues", "download-done", looks = listOf(Look.DARK, Look.LIGHT)) { Page(FakeQueues.of(7), queue = null) }

    @Composable
    private fun Menu(e: Entry.Download) {
        val fmt = rememberFormats()
        val line = downloadLine(e, fmt, problems(), stringResource(R.string.queue_starts_at, fmt.timeOfDay(60)))
        CompositionLocalProvider(LocalPictures provides pictures) {
            Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.4f)), contentAlignment = Alignment.BottomCenter) {
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(topStart = 30.dp, topEnd = 30.dp)).background(Ddm.colors.raised).padding(top = 24.dp, bottom = 16.dp)) {
                    DownloadMenu(e, fmt, line, acts, {}, {})
                }
            }
        }
    }

    @Test fun sheet_done() = rule.shoot("queues", "sheet-done") { Menu(FakeQueues.of(7)) }

    @Test fun sheet_waiting() = rule.shoot("queues", "sheet-waiting", looks = listOf(Look.DARK, Look.LONG)) { Menu(FakeQueues.of(3)) }

    @Test fun sort() = rule.shoot("queues", "sort", looks = listOf(Look.DARK, Look.LIGHT)) {
        Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
            Column(Modifier.clip(RoundedCornerShape(26.dp)).background(Ddm.colors.raised).padding(20.dp)) { SortRows(ListSort.SIZE, false) { _, _ -> } }
        }
    }

    @Test fun add_several() = rule.shoot("queues", "add-several") {
        val fmt = rememberFormats()
        fun found(url: String, look: Answer) = Found(url, look, look.usable)
        AddSeveralPage(
            text = "https://download.example.org/open-movies/Sintel_4K.mkv\nhttps://example.net/papers/comets.pdf\nhttps://example.com/article",
            onText = {}, onPaste = {},
            found = listOf(
                found("https://download.example.org/open-movies/Sintel_4K.mkv", Answer(Answer.State.READY, "Sintel_4K.mkv", 1_900L shl 20)),
                found("https://example.net/papers/comets.pdf", Answer(Answer.State.READY, "Comets and their orbits.pdf", 8L shl 20)),
                found("https://files.example.org/fonts.zip", Answer(Answer.State.LOOKING, "fonts.zip")),
                found("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10", Answer(Answer.State.MAGNET, "Cosmos Laundromat")),
                found("https://example.com/article", Answer(Answer.State.PAGE, "article")),
                found("https://example.com/old/gone.iso", Answer(Answer.State.BAD, "gone.iso", problem = Problem.GONE)),
            ),
            fmt = fmt, onTick = {}, queue = "Night", onQueue = {}, folder = stringResource(R.string.folder_use_default), onFolder = {}, busy = false, onBack = {}, onAdd = {},
        )
    }

    /** Video pages among the links: looked at by the phone (one still being looked at), a channel to open on its own. */
    @Test fun add_several_videos() = rule.shoot("queues", "add-several-videos") {
        val fmt = rememberFormats()
        fun found(url: String, look: Answer) = Found(url, look, look.usable)
        AddSeveralPage(
            text = "https://video.example.org/w/1\nhttps://video.example.org/w/2\nhttps://video.example.org/live/3\nhttps://video.example.org/c/blender",
            onText = {}, onPaste = {},
            found = listOf(
                found("https://video.example.org/w/1", Answer(Answer.State.VIDEO, "Sintel, the third open movie by the Blender Foundation", 214_000_000)),
                found("https://social.example.org/p/5", Answer(Answer.State.VIDEO, "Weekend in the hills", 19_200_000, count = 3)),
                found("https://video.example.org/live/3", Answer(Answer.State.VIDEO, "Jazz from the harbour, live", live = true)),
                found("https://video.example.org/w/4", Answer(Answer.State.LOOKING, "video.example.org/w/4")),
                found("https://download.example.org/open-movies/Sintel_4K.mkv", Answer(Answer.State.READY, "Sintel_4K.mkv", 1_900L shl 20)),
                found("https://video.example.org/c/blender", Answer(Answer.State.LIST, "Blender Foundation", count = 13)),
                found("https://video.example.org/w/8", Answer(Answer.State.BAD, "video.example.org/w/8", problem = Problem.NETWORK, again = true)),
                found("https://video.example.org/w/9", Answer(Answer.State.BAD, "video.example.org/w/9", problem = Problem.SIGN_IN)),
            ),
            fmt = fmt, onTick = {}, queue = "Night", onQueue = {}, folder = stringResource(R.string.folder_use_default), onFolder = {}, busy = false, onBack = {}, onAdd = {},
        )
    }

    @Test fun add_several_empty() = rule.shoot("queues", "add-several-empty", looks = listOf(Look.LIGHT)) {
        AddSeveralPage("", {}, {}, emptyList(), rememberFormats(), {}, "", {}, "", {}, busy = false, onBack = {}, onAdd = {})
    }

    @Test
    @Config(qualifiers = "w860dp-h400dp-land-xhdpi")
    fun downloads_landscape() = rule.shoot("queues", "downloads-landscape", looks = listOf(Look.DARK, Look.LIGHT)) { List(FakeQueues.ui()) }

    @Test
    @Config(qualifiers = "w1100dp-h800dp-land-mdpi")
    fun downloads_tablet() = rule.shoot("queues", "downloads-tablet", looks = listOf(Look.DARK, Look.LIGHT)) {
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f)) { List(FakeQueues.ui()) }
            DetailsPane({}) {
                val e = FakeQueues.film
                DownloadDetails(e, rememberFormats(), facts(e, FakeQueues.speeds, null, ""), acts) {}
            }
        }
    }
}
