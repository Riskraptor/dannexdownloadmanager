package ke.co.kavangi.dannex

import android.content.Context
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Motion
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.downloads.Downloads.Companion.UNDO_MS
import ke.co.kavangi.dannex.ui.phone.PhoneNav
import ke.co.kavangi.dannex.ui.phone.PhoneScreen
import ke.co.kavangi.dannex.ui.settings.Cat
import ke.co.kavangi.dannex.ui.settings.SettingsCategoryScreen
import ke.co.kavangi.dannex.ui.settings.SettingsNav
import ke.co.kavangi.dannex.ui.settings.SettingsScreen
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * On the phone: Settings as a person uses it (a search that finds a setting which works where it
 * is found, Advanced opened, Reset undone) and the Phone list's swipe (a row off the list with
 * Undo, then gone for good with its file kept). The settings are put back as they were after.
 */
@RunWith(AndroidJUnit4::class)
class SettingsOnPhoneTest {
    @get:Rule val rule = createComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()
    private val g get() = context.graph
    private lateinit var before: Settings
    private val folder = File(context.getExternalFilesDir(null), "ddm-test-swipe").apply { mkdirs() }
    private val nav = SettingsNav(openPair = {}, openComputer = {}, openAbout = {}, openLicenses = {}, openCat = {})

    @Before
    fun keep() {
        before = runBlocking { g.settings.current() }
    }

    @After
    fun restore() {
        runBlocking { g.settings.replace(before) }
        folder.deleteRecursively()
    }

    private fun settings(): Settings = runBlocking { g.settings.current() }

    private fun until(what: String, ms: Long = 5_000, ok: () -> Boolean) {
        rule.waitUntil(ms) { ok() }
        assertTrue(what, ok())
    }

    @Test
    fun a_search_finds_a_setting_that_works_where_it_is_found() {
        runBlocking { g.settings.update { it.copy(wifiOnly = true) } }
        rule.setContent { DdmTheme(ThemeChoice.LIGHT, motion = Motion.REDUCED) { SettingsScreen(nav, onBack = {}) } }
        rule.onNode(hasSetTextAction()).performTextInput("wifi")
        rule.onNodeWithText("Wi-Fi only").performClick()
        until("Wi-Fi only turned off") { !settings().wifiOnly }
        rule.onNodeWithText("Wi-Fi only").performClick()
        until("Wi-Fi only turned on again") { settings().wifiOnly }
    }

    @Test
    fun advanced_opens_and_reset_can_be_undone() {
        runBlocking { g.settings.update { it.copy(connections = 9, historyDays = 30) } }
        rule.setContent { DdmTheme(ThemeChoice.DARK, motion = Motion.REDUCED) { SettingsCategoryScreen(Cat.DATA, nav, onBack = {}) } }
        rule.onNodeWithText("Advanced").performClick()
        rule.onNodeWithText("Reset all settings").performScrollTo().performClick()
        rule.onNodeWithText("Reset").performClick()
        until("settings reset") { settings().connections == Settings().connections && settings().historyDays == 0 }
        rule.onNodeWithText("Undo").performClick()
        until("reset undone") { settings().connections == 9 && settings().historyDays == 30 }
    }

    @Test
    fun a_row_swiped_away_comes_back_with_undo_and_otherwise_goes_keeping_its_file() {
        val name = "swipe-test-${System.nanoTime()}.bin"
        val file = File(folder, name).apply { writeBytes(ByteArray(4096) { it.toByte() }) }
        val id = runBlocking {
            g.db.downloads().insert(
                DownloadEntity(
                    url = "https://example.org/$name", fileName = name, dir = folder.path, size = file.length(), done = file.length(),
                    state = DownloadState.DONE, finishedAt = System.currentTimeMillis(),
                ),
            )
        }
        try {
            rule.setContent {
                DdmTheme(ThemeChoice.LIGHT, motion = Motion.REDUCED) {
                    PhoneScreen(focus = null, onFocused = {}, nav = PhoneNav(torrent = {}, add = {}, addSeveral = {}, settings = {}, pair = {}, queues = {}, download = {}, page = {}))
                }
            }
            rule.waitUntil(5_000) { rule.onAllNodesWithTextCount(name) > 0 }
            // Swiped toward the start: off the list at once, with Undo.
            rule.onNodeWithText(name).performTouchInput { swipeLeft() }
            rule.waitUntil(5_000) { rule.onAllNodesWithTextCount(name) == 0 }
            rule.onNodeWithText("Undo").performClick()
            rule.waitUntil(5_000) { rule.onAllNodesWithTextCount(name) > 0 }
            assertEquals(DownloadState.DONE, runBlocking { g.db.downloads().get(id)?.state })
            // Swiped again and left: removed from the list for good, its file still on the phone.
            rule.onNodeWithText(name).performTouchInput { swipeLeft() }
            until("removed for good", UNDO_MS + 5_000) { runBlocking { g.db.downloads().get(id) } == null }
            assertTrue("the file stays", file.exists())
        } finally {
            runBlocking { g.db.downloads().delete(id) }
        }
    }

    private fun androidx.compose.ui.test.junit4.ComposeContentTestRule.onAllNodesWithTextCount(text: String): Int =
        onAllNodes(androidx.compose.ui.test.hasText(text), useUnmergedTree = true).fetchSemanticsNodes().size
}
