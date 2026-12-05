package ke.co.kavangi.dannex.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.ui.computers.Reach
import ke.co.kavangi.dannex.ui.computers.awayNow
import ke.co.kavangi.dannex.ui.computers.reachOf
import ke.co.kavangi.dannex.ui.oneui.LocalReducedMotion
import ke.co.kavangi.dannex.ui.pair.WelcomeScreen
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.NowPanel
import ke.co.kavangi.dannex.ui.phone.PhoneUi
import ke.co.kavangi.dannex.ui.phone.SetupCard
import ke.co.kavangi.dannex.ui.phone.byDay
import ke.co.kavangi.dannex.ui.share.ShareItem
import ke.co.kavangi.dannex.ui.share.ShareItems
import ke.co.kavangi.dannex.ui.shots.FakeData
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.transfer.SendFlow
import ke.co.kavangi.dannex.ui.transfer.AwayQuestion
import ke.co.kavangi.dannex.ui.transfer.BatchCount
import ke.co.kavangi.dannex.ui.transfer.BatchHeader
import ke.co.kavangi.dannex.ui.transfer.OutboxRow
import ke.co.kavangi.dannex.ui.transfer.Stage
import ke.co.kavangi.dannex.ui.transfer.stageOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The 2.3 overhaul's flows: what the person sees and what each tap does. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class)
class OverhaulUiTest {
    @get:Rule val rule = createComposeRule()

    private fun set(content: @androidx.compose.runtime.Composable () -> Unit) = rule.setContent {
        androidx.compose.runtime.CompositionLocalProvider(LocalReducedMotion provides true) {
            DdmTheme(ThemeChoice.DARK) { content() }
        }
    }

    @Test
    fun rows_group_by_the_day_they_came_and_never_move_between_days() {
        val day = 86_400_000L
        val groups = byDay(FakeData.downloads, FakeData.now)
        assertEquals(listOf(0, 1), groups.map { it.first })
        // Every row is in exactly one group, in the list's own order.
        assertEquals(FakeData.downloads.map { it.key }, groups.flatMap { g -> g.second.map { it.key } })
        // A row's day comes from when it was added, not from its state.
        val old = FakeData.downloads.first() as Entry.Download
        val finished = old.copy(d = old.d.copy(state = DownloadState.DONE))
        assertEquals(byDay(listOf(old), FakeData.now).single().first, byDay(listOf(finished), FakeData.now).single().first)
        assertEquals(2, byDay(listOf(old.copy(d = old.d.copy(addedAt = FakeData.now - 3 * day))), FakeData.now).single().first)
    }

    @Test
    fun a_sends_stage_follows_its_state() {
        val u = FakeData.uploads[0]
        assertEquals(Stage(0, false), stageOf(u.copy(state = DownloadState.QUEUED, sent = 0), null))
        assertEquals(Stage(0, false), stageOf(u.copy(sent = 0), null))
        assertEquals(Stage(1, false), stageOf(u, Live(u.sent, u.size, 1, 1)))
        assertEquals(Stage(2, false), stageOf(u.copy(sent = u.size), null))
        assertEquals(Stage(4, false), stageOf(u.copy(state = DownloadState.DONE), null))
        assertEquals(Stage(1, true), stageOf(u.copy(state = DownloadState.ERROR), null))
        assertEquals(Stage(0, true), stageOf(u.copy(state = DownloadState.ERROR, sent = 0), null))
    }

    @Test
    fun a_computer_is_connected_away_or_never_reached() {
        val (on, away, never) = FakeData.computers
        assertEquals(Reach.CONNECTED, reachOf(on))
        assertEquals(Reach.AWAY, reachOf(away))
        assertEquals(Reach.NEVER, reachOf(never))
        assertFalse(awayNow(on))
        assertTrue(awayNow(away))
        // Still being asked (the app just started): not said to be away.
        assertFalse(awayNow(ComputerState(FakeData.laptop, link = Link.CONNECTING)))
    }

    @Test
    fun the_welcome_pairs_or_skips() {
        var paired = 0
        var skipped = 0
        set { WelcomeScreen(onPair = { paired++ }, onSkip = { skipped++ }) }
        rule.onNodeWithTag("welcome-pair").performScrollTo().performClick()
        rule.onNodeWithTag("welcome-skip").performScrollTo().performClick()
        assertEquals(1, paired)
        assertEquals(1, skipped)
    }

    @Test
    fun the_setup_card_pairs_or_hides() {
        var paired = 0
        var hidden = 0
        set { SetupCard(onPair = { paired++ }, onHide = { hidden++ }) }
        rule.onNodeWithText("Pair").performClick()
        rule.onNodeWithText("Hide").performClick()
        assertEquals(1 to 1, paired to hidden)
    }

    @Test
    fun an_away_computer_is_said_before_sending() {
        var sent = 0
        var cancelled = 0
        set { AwayQuestion(FakeData.computers[1], 2, onSend = { sent++ }, onCancel = { cancelled++ }, inDialog = false) }
        rule.onNodeWithText("Office laptop is away").assertExists()
        rule.onNodeWithText("Send when it's back").performClick()
        rule.onNodeWithText("Cancel").performClick()
        assertEquals(1 to 1, sent to cancelled)
    }

    @Test
    fun several_items_are_ticked_one_is_a_card() {
        var ticked by mutableStateOf(setOf("a", "b"))
        val items = listOf(ShareItem("a", "one.jpg", null, "one.jpg"), ShareItem("b", "two.mp4", null, "two.mp4"))
        set { ShareItems(items, ticked, onTick = { k, on -> ticked = if (on) ticked + k else ticked - k }) }
        rule.onNodeWithTag("share-item-a").assertIsOn().performClick()
        rule.onNodeWithTag("share-item-a").assertIsOff()
        assertEquals(setOf("b"), ticked)
    }

    @Test
    fun a_failed_send_says_why_and_offers_retry() {
        var retried = 0
        val failed = FakeData.uploads[3]
        set { OutboxRow(failed, null, "Studio PC", rememberFormats(), onToggle = { retried++ }, onCancel = {}) }
        rule.onNodeWithText("Studio PC", substring = true).assertExists()
        rule.onNodeWithContentDescription("Retry").performClick()
        assertEquals(1, retried)
        // Its stops are named.
        rule.onAllNodesWithText("Saved").assertCountEquals(1)
    }

    @Test
    fun a_send_waiting_for_a_yes_refused_or_damaged_says_so() {
        var u by mutableStateOf(FakeData.uploads[1].copy(error = SendFlow.WAITING_FOR_OK))
        set { OutboxRow(u, null, "Studio PC", rememberFormats(), onToggle = {}, onCancel = {}) }
        rule.onNodeWithText("Waiting for Studio PC to say yes").assertExists()
        u = u.copy(error = SendFlow.SAID_YES)
        rule.onNodeWithText("Studio PC said yes: it goes next").assertExists()
        u = u.copy(state = DownloadState.ERROR, error = Failure.SAID_NO.name)
        rule.onNodeWithText("Studio PC said no. The file stays on this phone.").assertExists()
        u = u.copy(error = Failure.DAMAGED.name)
        rule.onNodeWithText("It didn't arrive whole on Studio PC, twice. It stays on this phone: try again.").assertExists()
        rule.onNodeWithContentDescription("Retry").assertExists()
    }

    @Test
    fun a_send_reading_its_checksum_and_files_sent_together_say_so() {
        val u = FakeData.uploads[1].copy(state = DownloadState.RUNNING, sent = 0)
        set {
            androidx.compose.foundation.layout.Column {
                OutboxRow(u, null, "Studio PC", rememberFormats(), onToggle = {}, onCancel = {}, checking = 0.4f)
                BatchHeader(BatchCount(3, 12, "Trip"), "Studio PC")
                BatchHeader(BatchCount(2, 2, null), "Studio PC")
            }
        }
        rule.onNodeWithText("Checking the file before sending", substring = true).assertExists()
        rule.onNodeWithText("Trip").assertExists()
        rule.onNodeWithText("3 of 12 files sent to Studio PC").assertExists()
        rule.onNodeWithText("2 files").assertExists()
        rule.onNodeWithText("2 of 2 files sent to Studio PC").assertExists()
    }

    @Test
    fun a_saved_send_says_where() {
        val done: UploadEntity = FakeData.uploads[2]
        set { OutboxRow(done, null, "Studio PC", rememberFormats(), onToggle = {}, onCancel = {}) }
        rule.onNodeWithText("Saved on Studio PC in C:\\Users\\me\\Downloads").assertExists()
    }

    @Test
    fun the_now_panel_pauses_all_and_keeps_its_height() {
        var paused = 0
        var ui by mutableStateOf(
            PhoneUi(entries = FakeData.downloads, all = 7, speed = 5_000_000, running = 2, activeDone = 100, activeSize = 1_000, unfinished = 5),
        )
        set { NowPanel(ui, rememberFormats(), onPauseAll = { paused++ }, onResumeAll = {}) }
        rule.onNodeWithContentDescription("Pause all").performClick()
        assertEquals(1, paused)
        val running = rule.onNodeWithTag("now-panel").fetchSemanticsNode().size.height
        ui = PhoneUi(entries = FakeData.downloads, all = 7)
        rule.waitForIdle()
        rule.onNodeWithText("All done").assertExists()
        val done = rule.onNodeWithTag("now-panel").fetchSemanticsNode().size.height
        // Nothing jumps: it never gets shorter under the finger.
        assertTrue("$done < $running", done >= running)
    }
}
