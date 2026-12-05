package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Search
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SkeletonComputer
import ke.co.kavangi.dannex.ui.computers.ComputerCard
import ke.co.kavangi.dannex.ui.computers.PairSteps
import ke.co.kavangi.dannex.ui.computers.PlumBadge
import androidx.compose.material.icons.rounded.Upload
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.FloatingAction
import ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace
import ke.co.kavangi.dannex.ui.oneui.FloatingNav
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.NavItem
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.phone.DownloadRow
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.phone.NowPanel
import ke.co.kavangi.dannex.ui.phone.PhoneUi
import ke.co.kavangi.dannex.ui.phone.TorrentRow
import ke.co.kavangi.dannex.ui.phone.byDay
import ke.co.kavangi.dannex.ui.rememberFormats
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The phone app's screens after the 2.3 overhaul, drawn from the parts the screens use. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class ScreenShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    @Composable
    private fun Tabs(selected: Int, action: Boolean) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            FloatingNav(
                items = listOf(
                    NavItem("Phone", Icons.Outlined.Download, Icons.Rounded.Download, "p"),
                    NavItem("Search", Icons.Outlined.Search, Icons.Rounded.Search, "s"),
                    NavItem("Computers", Icons.Outlined.Computer, Icons.Rounded.Computer, "c"),
                    NavItem("Player", Icons.Outlined.PlayCircle, Icons.Rounded.PlayCircle, "l"),
                ),
                selected = selected,
                onSelect = {},
                action = if (action) ({ FloatingAction(Icons.Rounded.Add, "Add", {}) }) else null,
            )
        }
    }

    private val phoneUi = PhoneUi(
        entries = FakeData.downloads, all = FakeData.downloads.size, speed = (5.3 * (1 shl 20)).toLong(), running = 2,
        activeDone = 955L shl 20, activeSize = 9_400L shl 20, unfinished = 5,
    )

    @Composable
    private fun PhoneList(ui: PhoneUi) {
        val fmt = rememberFormats()
        LargeTitleScreen(title = "Phone", subtitle = "7 items", bottomSpace = FloatingBarActionSpace) {
            item { NowPanel(ui, fmt, {}, {}) }
            item {
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip("All", true) {}
                    FilterChip("Active", false) {}
                    FilterChip("Done", false) {}
                    FilterChip("Torrents", false) {}
                }
            }
            byDay(ui.entries, FakeData.now).forEach { (day, group) ->
                item { SectionHeader(listOf("Today", "Yesterday", "Earlier")[day]) }
                itemsIndexed(group) { i, e ->
                    CardSegment(i, group.size) {
                        Box(Modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp)) {
                            when (e) {
                                is Entry.Download -> DownloadRow(e, fmt, { "Server refused (403)" }, false, if (e.d.computerId != null) "Studio PC" else null) {}
                                is Entry.Torrent -> TorrentRow(e, fmt, false) {}
                            }
                        }
                    }
                }
            }
        }
    }

    @Test fun phone() = rule.shoot("after", "phone") {
        PhoneList(phoneUi)
        Tabs(0, true)
    }

    @Test fun phone_all_done() = rule.shoot("after", "phone-all-done", looks = listOf(Look.DARK, Look.LIGHT)) {
        val done = FakeData.downloads.filterIsInstance<Entry.Download>().filter { it.d.state == DownloadState.DONE }
        PhoneList(PhoneUi(entries = done, all = done.size))
        Tabs(0, true)
    }

    @Test fun phone_empty() = rule.shoot("after", "phone-empty") {
        LargeTitleScreen(title = "Phone", subtitle = "Nothing downloading") {
            item {
                EmptyState(
                    "Nothing downloading",
                    "Share a link with DDM from any app (TikTok, YouTube, your browser), or tap + to paste one.",
                    scene = Scene.PHONE,
                    action = { PillButton("Add a download") {} },
                )
            }
        }
        Tabs(0, true)
    }

    @Test fun phone_loading() = rule.shoot("after", "phone-loading", looks = listOf(Look.DARK, Look.LIGHT)) {
        LargeTitleScreen(title = "Phone", subtitle = "") {
            items(5) { i -> CardSegment(i, 5) { SkeletonRow() } }
        }
        Tabs(0, true)
    }

    @Test fun computers() = rule.shoot("after", "computers", settleMs = 3_000) {
        val fmt = rememberFormats()
        LargeTitleScreen(title = "Computers", subtitle = "1 connected", bottomSpace = FloatingBarActionSpace) {
            FakeData.computers.forEach { s -> item { ComputerCard(s, fmt, {}, {}, {}) } }
            item {
                Card {
                    OneRow("Sending 2 files", summary = "Wedding video.mp4", leading = { PlumBadge(Icons.Rounded.Upload) }, onClick = {})
                }
            }
        }
        Tabs(2, true)
    }

    @Test fun computers_empty() = rule.shoot("after", "computers-empty") {
        LargeTitleScreen(title = "Computers", subtitle = "None paired") {
            item {
                EmptyState(
                    "Pair a computer",
                    "Watch and control the downloads of DDM on your computer, send it links, and receive the files it sends you.",
                    scene = Scene.COMPUTER,
                    action = { PillButton("Pair") {} },
                )
            }
            item { PairSteps() }
        }
        Tabs(2, false)
    }

    @Test fun computers_loading() = rule.shoot("after", "computers-loading", looks = listOf(Look.DARK, Look.LIGHT)) {
        LargeTitleScreen(title = "Computers", subtitle = "") {
            items(2) { SkeletonComputer() }
        }
        Tabs(2, false)
    }

    @Test fun kinds() =rule.shoot("after", "kind-icons", looks = listOf(Look.DARK, Look.LIGHT)) {
        Row(Modifier.padding(24.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            listOf("a.mp4", "a.mp3", "a.jpg", "a.zip", "a.pdf", "a.apk", "a.bin").forEach { Box(Modifier.size(48.dp)) { KindIcon(it) } }
        }
    }
}
