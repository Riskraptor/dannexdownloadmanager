package ke.co.kavangi.dannex.ui.settings

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * Every setting in Settings: listed once, in a group, its words there in every language DDM has
 * (English where a translation hasn't come yet), and found by what a person would type.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class SettingsCatalogTest {
    private val app: Application get() = ApplicationProvider.getApplicationContext()

    private fun find(query: String) = SettingsSearch.find(query, CATALOG.filter { it.shown(app) }, app::getString).map { it.key }

    @Test
    fun each_setting_is_listed_once_and_every_group_has_some() {
        val keys = CATALOG.map { it.key }
        assertEquals("keys listed twice: ${keys.groupBy { it }.filterValues { it.size > 1 }.keys}", keys.size, keys.toSet().size)
        Cat.entries.forEach { cat -> assertTrue("$cat has no settings", CATALOG.any { it.cat == cat }) }
        // The main page shows every group, each once.
        assertEquals(Cat.entries.toSet(), Cat.CARDS.flatten().toSet())
        assertEquals(Cat.entries.size, Cat.CARDS.flatten().size)
        Cat.entries.forEach { assertEquals(it, Cat.of(it.route)) }
    }

    @Test
    fun every_group_keeps_its_rare_settings_under_advanced_but_never_all_of_them() {
        Cat.entries.forEach { cat ->
            val items = CATALOG.filter { it.cat == cat }
            assertTrue("$cat shows nothing until Advanced is opened", items.any { !it.advanced })
        }
        assertTrue(CATALOG.single { it.key == "reset" }.advanced)
        assertTrue(CATALOG.single { it.key == "torrent_port" }.advanced)
        assertTrue(!CATALOG.single { it.key == "wifi_only" }.advanced)
    }

    @Test
    fun every_word_of_settings_is_there_in_each_language() {
        for (lang in listOf("en", "de", "ar")) {
            RuntimeEnvironment.setQualifiers(lang)
            val res = app.resources
            CATALOG.forEach { i ->
                (listOf(i.title, i.section, i.cat.title) + i.words).forEach { id ->
                    assertTrue("${i.key} has an empty string in $lang", res.getString(id).isNotBlank())
                }
            }
        }
    }

    @Test
    fun what_a_person_types_finds_the_setting() {
        assertEquals("wifi_only", find("wifi").first())
        assertEquals("wifi_only", find("Wi-Fi").first())
        assertTrue(find("roaming").contains("roaming"))
        assertTrue(find("sharing complete").contains("seed"))
        assertTrue(find("theme").contains("theme"))
        assertTrue(find("subtitle").containsAll(listOf("subtitle_size", "subtitle_color")))
        // A group's name finds its settings too.
        assertTrue(find("battery").contains("charging_big"))
        assertTrue(find("xyzzy").isEmpty())
        assertTrue(find("").isEmpty())
    }

    @Test
    fun a_title_match_comes_before_a_summary_match() {
        val found = find("limit")
        val titled = found.indexOf("speed_limit")
        assertTrue("speed limit not found: $found", titled >= 0)
        // Every item found only by its other words comes after those whose title has it.
        val byTitle = CATALOG.filter { it.key in found && SettingsSearch.rank("limit", app.getString(it.title)) < 3 }.map { it.key }
        assertEquals(byTitle.toSet(), found.take(byTitle.size).toSet())
    }
}
