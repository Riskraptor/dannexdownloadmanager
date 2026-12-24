package ke.co.kavangi.dannex.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.Look
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.ui.oneui.LocalReducedMotion
import ke.co.kavangi.dannex.ui.phone.AddSeveralPage
import ke.co.kavangi.dannex.ui.phone.DownloadActs
import ke.co.kavangi.dannex.ui.phone.DownloadMenu
import ke.co.kavangi.dannex.ui.phone.DownloadRow
import ke.co.kavangi.dannex.ui.phone.Filter
import ke.co.kavangi.dannex.ui.phone.Found
import ke.co.kavangi.dannex.ui.phone.ListChips
import ke.co.kavangi.dannex.ui.phone.NowPanel
import ke.co.kavangi.dannex.ui.phone.addressOf
import ke.co.kavangi.dannex.ui.phone.mainAction
import ke.co.kavangi.dannex.ui.queues.QueueCard
import ke.co.kavangi.dannex.ui.queues.QueueHero
import ke.co.kavangi.dannex.ui.queues.QueueRulesPart
import ke.co.kavangi.dannex.ui.shots.FakeQueues
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The Downloads page and the queues: what each tap does. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h1600dp")
class DownloadsUiTest {
    @get:Rule val rule = createComposeRule()

    private fun set(content: @Composable () -> Unit) = rule.setContent {
        CompositionLocalProvider(LocalReducedMotion provides true) {
            DdmTheme(ThemeChoice.DARK) { content() }
        }
    }

    private val done = mutableListOf<String>()
    private fun acts(looks: Boolean = false) = DownloadActs(
        open = { done += "open" }, toggle = { done += "toggle" }, now = { done += "now" }, share = { done += "share" }, copyLink = { done += "copy" },
        again = { done += "again" }, rename = { done += "rename" }, move = { done += "move" }, queue = { done += "queue" }, address = { done += "address" },
        look = { done += "look" }, looks = { looks }, checksum = { done += "checksum" }, remove = { done += "remove" },
    )

    @Test
    fun a_finished_files_sheet_offers_everything_there_is_to_do_with_it() {
        var closed = 0
        val e = FakeQueues.of(7)
        set { Column { DownloadMenu(e, rememberFormats(), "412 MB" to null, acts(), { closed++ }, null) } }
        rule.onNodeWithTag("download-main").performClick()
        for (label in listOf("Share", "Rename", "Move to a folder", "Copy link", "Download again", "Checksum")) rule.onNodeWithText(label).performClick()
        assertEquals(listOf("open", "share", "rename", "move", "copy", "again", "checksum"), done)
        assertEquals("each closes the sheet", 7, closed)
    }

    @Test
    fun a_download_that_was_a_page_offers_its_videos() {
        val e = FakeQueues.of(1).let { it.copy(d = it.d.copy(state = DownloadState.ERROR, error = Problem.WEB_PAGE.code), live = null) }
        set { Column { DownloadMenu(e, rememberFormats(), "" to null, acts(looks = true), {}, null) } }
        rule.onNodeWithText("Find the videos on this page").performClick()
        assertEquals(listOf("look"), done)
    }

    /** Stopped, a recording becomes its file: it isn't "Pause". A video's address is its page, looked up again by itself. */
    @Test
    fun a_recording_is_stopped_and_kept() {
        val e = FakeQueues.of(1).let {
            it.copy(d = it.d.copy(size = -1, media = "{}", page = "https://video.example.org/w/1"), live = Live(1 shl 20, -1, 1000, 1, step = Live.Step.RECORDING, recorded = 61_000))
        }
        set { Column { DownloadMenu(e, rememberFormats(), "" to null, acts(), {}, null) } }
        rule.onNodeWithText("Stop and keep").performClick()
        assertEquals(listOf("toggle"), done)
        rule.onNodeWithText("Use a new address").assertDoesNotExist()
        assertEquals("https://video.example.org/w/1", addressOf(e.d))
        assertEquals(R.string.action_pause, mainAction(e.d).first)
    }

    @Test
    fun one_that_waits_for_its_queue_can_be_downloaded_now() {
        set { Column { DownloadMenu(FakeQueues.of(3), rememberFormats(), "Night starts at 01:00" to null, acts(), {}, null) } }
        rule.onNodeWithText("Download now").performClick()
        rule.onNodeWithText("Choose a queue").performClick()
        assertEquals(listOf("now", "queue"), done)
    }

    @Test
    fun a_finished_row_opens_or_plays_and_says_when_it_finished() {
        val opened = mutableListOf<Long>()
        set {
            Column {
                for (id in listOf(6L, 9L)) DownloadRow(FakeQueues.of(id), rememberFormats(), { "" }, false, null, onOpen = { opened += id }) {}
            }
        }
        rule.onNodeWithContentDescription("Play").performClick()
        rule.onNodeWithContentDescription("Open").performClick()
        assertEquals(listOf(6L, 9L), opened)
        rule.onAllNodesWithText("Finished", substring = true).assertCountEquals(2)
    }

    @Test
    fun the_chips_show_their_counts_and_hide_what_there_is_none_of() {
        var picked: Filter? = null
        val ui = FakeQueues.ui(listOf(FakeQueues.of(4), FakeQueues.of(5)))
        set { ListChips(ui, { picked = it }, {}) }
        rule.onNodeWithText("Failed").performClick()
        assertEquals(Filter.FAILED, picked)
        rule.onNodeWithText("Torrents").assertDoesNotExist()
        rule.onNodeWithText("Music").assertDoesNotExist()
        rule.onNodeWithText("Finished").assertExists()
    }

    @Test
    fun the_band_starts_a_queue_that_rests_before_its_hour() {
        var started = 0
        val waiting = FakeQueues.ui(listOf(FakeQueues.of(3)))
        set { NowPanel(waiting, rememberFormats(), {}, {}, onStartQueue = { started++ }) }
        rule.onNodeWithText("Night starts at").assertExists()
        rule.onNodeWithContentDescription("Start now").performClick()
        assertEquals(1, started)
    }

    @Test
    fun a_queues_card_starts_stops_and_opens() {
        val did = mutableListOf<String>()
        val (main, night) = FakeQueues.views
        set {
            Column {
                for (v in listOf(main, night)) {
                    QueueCard(v, rememberFormats(), Modifier, null, null, null, onOpen = { did += "open ${v.q.id}" }) { did += "run ${v.q.id}" }
                }
            }
        }
        rule.onNodeWithText("Stop").performClick()
        rule.onNodeWithText("Start now").performClick()
        rule.onNodeWithTag("queue-2").performClick()
        assertEquals(listOf("run 1", "run 2", "open 2"), did)
        rule.onNodeWithText("2 at once", substring = true, useUnmergedTree = true).assertExists()
    }

    @Test
    fun a_queues_rules_change_one_at_a_time() {
        var q by mutableStateOf(QueueEntity(id = 2, name = "Night"))
        set { Column { QueueRulesPart(q, rememberFormats(), { edit -> q = edit(q) }, {}) } }
        rule.onNodeWithText("Start by itself").performClick()
        assertEquals(true, q.timed)
        rule.onNodeWithText("Stop at an hour").performClick()
        assertEquals(true, q.stops)
        rule.onNodeWithText("Only while charging").performClick()
        assertEquals(true, q.charging)
        rule.onNodeWithText("Start by itself").performClick()
        assertFalse(q.timed)
        assertEquals("its hour is kept for another time", true, q.stops)
    }

    @Test
    fun several_links_are_ticked_and_added_together() {
        var left by mutableStateOf(emptySet<String>())
        var went = 0
        val looks = mapOf(
            "https://example.org/a.mp4" to Look(Look.State.READY, "a.mp4", 700),
            "https://example.org/b.mp4" to Look(Look.State.READY, "b.mp4", 300),
            "https://example.org/page" to Look(Look.State.PAGE, "page"),
        )
        set {
            AddSeveralPage(
                "three links", {}, {}, looks.map { (u, l) -> Found(u, l, l.usable && u !in left) }, rememberFormats(), onTick = { left = left + it.url },
                queue = "Night", onQueue = {}, folder = "Downloads", onFolder = {}, busy = false, onBack = {}, onAdd = { went++ },
            )
        }
        rule.onNodeWithTag("several-go").assertIsEnabled()
        rule.onNodeWithText("Download 2 files").performClick()
        assertEquals(1, went)
        rule.onNodeWithText("page").performClick()
        assertEquals("a page can't be ticked", emptySet<String>(), left)
        rule.onNodeWithText("a.mp4").performClick()
        rule.onNodeWithText("b.mp4").performClick()
        rule.onNodeWithTag("several-go").assertIsNotEnabled()
        // Nothing ticked: no "0 files" on the button.
        rule.onNodeWithText("Download").assertIsNotEnabled()
    }

    @Test
    fun a_video_page_is_ticked_with_the_files_and_a_list_is_opened_instead() {
        var left by mutableStateOf(emptySet<String>())
        var opened: String? = null
        val looks = mapOf(
            "https://example.org/a.mp4" to Look(Look.State.READY, "a.mp4", 700),
            "https://video.example.org/w/1" to Look(Look.State.VIDEO, "Sintel", 214_000_000),
            "https://video.example.org/c/open" to Look(Look.State.LIST, "Open movies", count = 13),
        )
        set {
            AddSeveralPage(
                "three links", {}, {}, looks.map { (u, l) -> Found(u, l, l.usable && u !in left) }, rememberFormats(), onTick = { left = left + it.url },
                queue = "Night", onQueue = {}, folder = "Downloads", onFolder = {}, busy = false, onBack = {}, onOpen = { opened = it.url }, onAdd = {},
            )
        }
        rule.onNodeWithText("Download 2 files").assertIsEnabled()
        rule.onNodeWithText("Video ·", substring = true).assertExists()
        rule.onNodeWithText("13 videos · tap to choose", substring = true).assertExists()
        rule.onNodeWithText("Open movies").performClick()
        assertEquals("its own sheet", "https://video.example.org/c/open", opened)
        assertEquals("a list is never ticked", emptySet<String>(), left)
        rule.onNodeWithText("Sintel").performClick()
        assertEquals(setOf("https://video.example.org/w/1"), left)
        rule.onNodeWithText("Download 1 file").assertIsEnabled()
    }

    @Test
    fun a_page_the_network_kept_from_being_looked_at_is_tapped_to_look_again_and_a_signed_in_one_isnt() {
        val again = mutableListOf<String>()
        val ticked = mutableListOf<String>()
        val looks = mapOf(
            "https://video.example.org/w/1" to Look(Look.State.BAD, "video.example.org/w/1", problem = Problem.NETWORK, again = true),
            "https://video.example.org/w/2" to Look(Look.State.BAD, "video.example.org/w/2", problem = Problem.SIGN_IN),
        )
        set {
            AddSeveralPage(
                "two links", {}, {}, looks.map { (u, l) -> Found(u, l, false) }, rememberFormats(), onTick = { ticked += it.url },
                queue = "Main", onQueue = {}, folder = "Downloads", onFolder = {}, busy = false, onBack = {}, onAgain = { again += it.url }, onAdd = {},
            )
        }
        rule.onNodeWithText("The server didn't answer yet · tap to look again", substring = true).assertExists()
        rule.onNodeWithText("video.example.org/w/1").performClick()
        assertEquals(listOf("https://video.example.org/w/1"), again)
        rule.onNodeWithText("signed in", substring = true).assertExists()
        rule.onNodeWithText("tap to look again", substring = true).assertExists()
        rule.onNodeWithText("video.example.org/w/2").performClick()
        assertEquals("a page that won't pass isn't asked again", listOf("https://video.example.org/w/1"), again)
        assertFalse("nor ticked", ticked.isNotEmpty())
    }

    @Test
    fun a_stopped_queue_says_so_large_and_when_it_opens_again_below() {
        val stopped = FakeQueues.views.last().copy(standing = Standing.Stopped(System.currentTimeMillis() + 3_600_000))
        set { QueueHero(stopped, rememberFormats()) {} }
        rule.onNodeWithText("Stopped").assertExists()
        rule.onNodeWithText("Starts at", substring = true).assertExists()
    }
}
