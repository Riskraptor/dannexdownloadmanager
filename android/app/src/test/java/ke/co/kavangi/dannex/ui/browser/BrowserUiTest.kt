package ke.co.kavangi.dannex.ui.browser

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import ke.co.kavangi.dannex.browser.Find
import ke.co.kavangi.dannex.browser.Held
import ke.co.kavangi.dannex.browser.Known
import ke.co.kavangi.dannex.browser.MadeFile
import ke.co.kavangi.dannex.browser.SearchEngine
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.ui.oneui.LocalReducedMotion
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import ke.co.kavangi.dannex.video.PageMedia.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The browser's screens: what each tap does, and what TalkBack is told. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp")
class BrowserUiTest {
    @get:Rule val rule = createComposeRule()

    private fun set(content: @Composable () -> Unit) = rule.setContent {
        CompositionLocalProvider(LocalReducedMotion provides true) {
            DdmTheme(ThemeChoice.DARK) { Column(androidx.compose.ui.Modifier.verticalScroll(rememberScrollState())) { content() } }
        }
    }

    private val one = Find("https://a.example/one.mp4", Kind.VIDEO, "one.mp4", playing = true)
    private val two = Find("https://a.example/two.mp3", Kind.AUDIO, "two.mp3", size = 5L shl 20)
    private val shut = Find("https://a.example/three.m3u8", Kind.STREAM, "three.mp4", locked = true)

    @Test
    fun what_plays_is_ticked_and_the_ticked_ones_are_saved() {
        val saved = mutableListOf<List<String>>()
        set { FindsContent("a.example", listOf(one, two, shut), onSave = { l -> saved += l.map { it.name } }) }
        rule.onNodeWithTag("browser-save-ticked").performScrollTo().assertIsEnabled().performClick()
        rule.onNodeWithText("Choose all").performScrollTo().performClick()
        rule.onNodeWithTag("browser-save-ticked").performScrollTo().performClick()
        assertEquals("what is protected can't be ticked", listOf(listOf("one.mp4"), listOf("one.mp4", "two.mp3")), saved)
        rule.onNodeWithText("Choose all").performScrollTo().performClick()
        rule.onNodeWithTag("browser-save-ticked").performScrollTo().assertIsNotEnabled()
    }

    @Test
    fun choose_all_tells_when_only_some_are_chosen() {
        set { FindsContent("a.example", listOf(one, two, shut)) }
        fun says(s: ToggleableState) = rule.onNodeWithText("Choose all").performScrollTo().assert(SemanticsMatcher.expectValue(SemanticsProperties.ToggleableState, s))
        says(ToggleableState.Indeterminate)
        rule.onNodeWithText("Choose all").performClick()
        says(ToggleableState.On)
        rule.onNodeWithText("Choose all").performClick()
        says(ToggleableState.Off)
    }

    @Test
    fun only_what_can_be_saved_is_counted() {
        var finds by mutableStateOf(listOf(one, two, shut))
        set { FindsContent("a.example", finds, locked = true) }
        rule.onNodeWithText("2 things to save on this page").assertExists()
        finds = listOf(shut)
        rule.onNodeWithText("Nothing here can be saved").assertExists()
        rule.onNodeWithText("protected video", substring = true).assertExists()
        // Nor is the person told to wait for it.
        finds = emptyList()
        rule.onNodeWithText("Nothing here can be saved").assertExists()
        rule.onNodeWithText("Nothing to save yet").assertDoesNotExist()
    }

    @Test
    fun the_title_counts_the_rows_that_can_be_saved() {
        val words = Find("https://a.example/one.en.vtt", Kind.SUBTITLES, "one.en.vtt")
        set { FindsContent("a.example", listOf(one, two, words, shut)) }
        rule.onNodeWithText("3 things to save on this page").assertExists()
        rule.onNodeWithText("Sounds").performClick()
        rule.onNodeWithText("1 thing to save on this page").assertExists()
        rule.onNodeWithText("Subtitles").performClick()
        rule.onNodeWithText("1 thing to save on this page").assertExists()
    }

    @Test
    fun what_is_known_of_a_video_comes_before_what_to_do_with_it() {
        assertEquals("\u20661080p\u2069 ·\u00A0\u206612:34\u2069 ·\u00A0\u2066148\u00A0MB\u2069\nNext", factLine(listOf("1080p", "12:34", "148 MB"), "Next"))
        assertEquals("Next", factLine(emptyList(), "Next"))
        // An Arabic size stays in the line's own direction, number beside its unit; a piece set apart
        // already is set apart once: no line holds more than two levels of direction.
        val mb = "148 \u0645\u064A\u063A\u0627\u0628\u0627\u064A\u062A"
        assertEquals("\u20665:12\u2069 ·\u00A0148\u00A0\u0645\u064A\u063A\u0627\u0628\u0627\u064A\u062A", factLine(listOf("\u20665:12\u2069", mb)))
        assertEquals("\u2066700\u00A0MB\u2069 ·\u00A0\u2066from films.example\u2069", factLine(listOf("700 MB", "from \u2066films.example\u2069")))
        for (line in listOf(factLine(listOf("\u20661080p\u2069", "\u206612:34\u2069", mb)), factLine(listOf(mb, "from \u2066films.example\u2069")))) {
            assertEquals(0, java.text.Bidi(line, java.text.Bidi.DIRECTION_RIGHT_TO_LEFT).let { b -> (0 until line.length).count { b.getLevelAt(it) > 2 } })
        }
        assertEquals("", factLine(emptyList()))
        set { FindsContent("a.example", listOf(Find("https://a.example/film.m3u8", Kind.STREAM, "film.mp4", height = 1080, seconds = 754))) }
        val words = rule.onNodeWithTag("browser-find").fetchSemanticsNode().config[SemanticsProperties.Text].joinToString("\n") { it.text }
        assertTrue(words, words.indexOf("1080p") in 0..<words.indexOf("12:34") && words.indexOf("12:34") < words.indexOf("quality"))
    }

    @Test
    fun a_group_shows_its_own_kind_and_pictures_are_looked_for_when_wanted() {
        var looked = 0
        set { FindsContent("a.example", listOf(one, two), onPictures = { looked++ }) }
        rule.onNodeWithText("Sounds").performClick()
        rule.onAllNodesWithText("one.mp4").assertCountEquals(0)
        rule.onNodeWithText("two.mp3").assertExists()
        assertEquals(0, looked)
        rule.onNodeWithText("Pictures").performScrollTo().performClick()
        assertEquals(1, looked)
    }

    @Test
    fun typing_offers_to_open_or_to_search_and_go_does_it() {
        var text by mutableStateOf(TextFieldValue("", TextRange(0)))
        var went = 0
        val known = Offer(Known("https://example.org/", "Example", 0, 2))
        var chosen: Offer? = null
        rule.setContent {
            DdmTheme(ThemeChoice.DARK) {
                AddressContent(text, { text = it }, SearchEngine.STARTPAGE, false, listOf(known), false, { null }, null, { went++ }, { chosen = it }, {}, {})
            }
        }
        rule.onNodeWithTag("browser-field").performTextInput("weather today")
        rule.onNodeWithText("Startpage", substring = true).assertExists()
        rule.onNodeWithTag("browser-field").performImeAction()
        assertEquals(1, went)
        rule.onNodeWithText("Example").performClick()
        assertEquals(known, chosen)
    }

    @Test
    fun a_file_the_page_makes_can_be_saved_while_it_comes_and_a_usual_one_may_start_later() {
        var look by mutableStateOf(SaveLook("song.mp3", made = MadeFile.State.COMING, folder = "Download/DDM"))
        val done = mutableListOf<String>()
        set { SaveContent(look, onStart = { done += "start" }, onLater = { done += "later" }) }
        for (made in listOf(MadeFile.State.COMING, MadeFile.State.WAITING, MadeFile.State.HERE)) {
            look = look.copy(made = made)
            rule.onNodeWithTag("browser-save-start").performScrollTo().assertIsEnabled()
        }
        look = look.copy(busy = true)
        rule.onNodeWithTag("browser-save-start").assertIsNotEnabled()
        look = look.copy(busy = false)
        // Not given, or no room for it: there is nothing to save, and one reason why.
        for (made in listOf(MadeFile.State.BROKEN, MadeFile.State.FULL)) {
            look = look.copy(made = made, failed = true)
            rule.onNodeWithTag("browser-save-start").performScrollTo().assertIsNotEnabled()
            rule.onNodeWithText("It couldn't be saved", substring = true).assertDoesNotExist()
        }
        look = look.copy(made = MadeFile.State.HERE, failed = false)
        rule.onNodeWithTag("browser-save-later").assertDoesNotExist()
        look = look.copy(made = null, size = 4_000_000)
        rule.onNodeWithTag("browser-save-later").performScrollTo().performClick()
        rule.onNodeWithTag("browser-save-start").performScrollTo().performClick()
        assertEquals(listOf("later", "start"), done)
        look = look.copy(name = " ")
        rule.onNodeWithTag("browser-save-start").assertIsNotEnabled()
    }

    @Test
    fun the_bars_say_what_they_are() {
        val done = mutableListOf<String>()
        set {
            BarsForTest(
                BarLook("films.example", back = true, finds = 3, tabs = 4, stopped = 12),
                BarDeeds(finds = { done += "finds" }, tabs = { done += "tabs" }, reload = { done += "reload" }, back = { done += "back" }, menu = { done += "menu" }),
            )
        }
        rule.onNodeWithTag("browser-comet").performClick()
        rule.onNodeWithTag("browser-tabs").performClick()
        rule.onNodeWithTag("browser-menu").performClick()
        rule.onNodeWithContentDescription("Back").performClick()
        assertEquals(listOf("finds", "tabs", "menu", "back"), done)
        rule.onNodeWithContentDescription("3 ", substring = true).assertExists()
    }

    @Composable
    private fun BarsForTest(look: BarLook, deeds: BarDeeds) {
        TopBar(look, deeds)
        BottomBar(look, deeds)
    }

    @Test
    fun a_link_that_is_no_page_is_only_copied_or_shared() {
        val done = mutableListOf<String>()
        set { HeldContent(Held("mailto:me@example.org", "Write to me"), HeldDeeds(open = { _, i -> done += i.name }, copy = { done += it })) }
        rule.onAllNodesWithText("Download the link").assertCountEquals(0)
        rule.onNodeWithText("Copy link").performClick()
        assertEquals(listOf("mailto:me@example.org"), done)
    }

    @Test
    fun the_shield_is_lowered_for_one_site() {
        var here: Boolean? = null
        set { ShieldContent("films.example", Shield.State.UP, true, true, 3, 40, onHere = { here = it }) }
        rule.onNodeWithText("films.example", substring = true).performClick()
        assertEquals(false, here)
    }
}
