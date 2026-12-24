package ke.co.kavangi.dannex.data

import ke.co.kavangi.dannex.browser.BrowserSettings
import ke.co.kavangi.dannex.browser.SearchEngine
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Export and Import: the settings carried to another phone as they were, this phone's folders
 * and first-start answers left where they are, anything strange in a file left out.
 */
class SettingsFileTest {
    private val mine = Settings(
        connections = 12, wifiOnly = false, theme = ThemeChoice.DARK, accent = Accent.EMBER, seekSeconds = 30,
        scheduleOn = true, scheduleDays = Days.WEEKEND, clipboardKinds = setOf(ClipKinds.FILES),
        targets = mapOf(ShareTarget.KIND_VIDEO to "pc-1", ShareTarget.KIND_TORRENT to ShareTarget.PHONE),
        shareTarget = "pc-1", torrentEncryption = TorrentEncryption.OFF, historyDays = 7,
        folderUri = "content://tree/mine", folderLabel = "Mine", receivedUri = "content://tree/r", askedBattery = true, welcomeDone = true,
    )

    private val browser = BrowserSettings(engine = SearchEngine.BRAVE, shield = false, textSize = 130, historyDays = 7, listsAt = 99)

    private val other = Settings(folderUri = "content://tree/theirs", folderLabel = "Theirs", askedPhone = true, setupHidden = true)

    @Test
    fun a_file_is_dannex_s_and_holds_no_folders() {
        val root = Json.parseToJsonElement(SettingsFile.export(mine, browser)).jsonObject
        assertEquals(SettingsFile.APP, root["app"]!!.jsonPrimitive.content)
        assertEquals(SettingsFile.VERSION, root["version"]!!.jsonPrimitive.int)
        val keys = root["settings"]!!.jsonObject.keys
        listOf("folder_uri", "folder_label", "received_uri", "kind_folders", "torrent_uri", "asked_battery", "welcome_done").forEach {
            assertFalse("$it is this phone's", it in keys)
        }
        assertTrue("connections" in keys && "theme" in keys && "schedule_days" in keys)
    }

    @Test
    fun imported_on_another_phone_every_setting_comes_and_its_folders_stay() {
        val got = SettingsFile.import(SettingsFile.export(mine, browser), other, computers = setOf("pc-1"))
        // What the file carries…
        assertEquals(mine.copy(
            folderUri = other.folderUri, folderLabel = other.folderLabel, receivedUri = other.receivedUri,
            askedBattery = other.askedBattery, welcomeDone = other.welcomeDone, askedPhone = other.askedPhone, setupHidden = other.setupHidden,
        ), got)
    }

    @Test
    fun the_browsers_settings_come_along_and_an_older_file_leaves_them() {
        val here = BrowserSettings(forgetSites = true, listsAt = 5)
        assertEquals(browser.copy(listsAt = 5), SettingsFile.importBrowser(SettingsFile.export(mine, browser), here))
        assertEquals(here, SettingsFile.importBrowser("""{"app":"${SettingsFile.APP}","version":1,"settings":{}}""", here))
        assertEquals(here, SettingsFile.importBrowser("""{"browser":{"shield":"no","text_size":true,"else":1}}""", here))
    }

    @Test
    fun a_computer_this_phone_hasnt_paired_goes_back_to_ask() {
        val got = SettingsFile.import(SettingsFile.export(mine, browser), other, computers = emptySet())
        assertEquals(ShareTarget.ASK, got.targetFor(ShareTarget.KIND_VIDEO))
        assertEquals(ShareTarget.ASK, got.shareTarget)
        assertEquals(ShareTarget.PHONE, got.targetFor(ShareTarget.KIND_TORRENT))
    }

    @Test
    fun strange_values_are_left_out_and_wild_ones_kept_in_range() {
        val text = """
            {"app":"${SettingsFile.APP}","version":1,"settings":{
              "connections":400,
              "wifi_only":"no",
              "theme":42,
              "accent":"GREEN",
              "folder_uri":"content://tree/sneaky",
              "made_up_key":true,
              "seek_seconds":[1,2]
            }}
        """.trimIndent()
        val got = SettingsFile.import(text, other, emptySet())
        assertEquals(Settings.MAX_CONNECTIONS, got.connections)
        assertEquals(other.wifiOnly, got.wifiOnly)
        assertEquals(other.theme, got.theme)
        assertEquals(Accent.GREEN, got.accent)
        // A folder can't come in a file: its permission belongs to the phone that picked it.
        assertEquals(other.folderUri, got.folderUri)
        assertEquals(other.seekSeconds, got.seekSeconds)
    }

    @Test
    fun what_isnt_a_settings_file_is_refused() {
        assertThrows(SettingsFile.NotSettings::class.java) { SettingsFile.import("not json at all", other, emptySet()) }
        assertThrows(SettingsFile.NotSettings::class.java) { SettingsFile.import("""{"app":"something-else","version":1,"settings":{}}""", other, emptySet()) }
        assertThrows(SettingsFile.NotSettings::class.java) { SettingsFile.import("""{"app":"${SettingsFile.APP}","settings":{}}""", other, emptySet()) }
        assertThrows(SettingsFile.NotSettings::class.java) { SettingsFile.import("""{"app":"${SettingsFile.APP}","version":1}""", other, emptySet()) }
        // Made by a newer Dannex: refused rather than half read.
        val newer = JsonObject(mapOf("app" to JsonPrimitive(SettingsFile.APP), "version" to JsonPrimitive(SettingsFile.VERSION + 1), "settings" to JsonObject(emptyMap())))
        assertThrows(SettingsFile.NotSettings::class.java) { SettingsFile.import(newer.toString(), other, emptySet()) }
    }

    @Test
    fun an_empty_file_changes_nothing() {
        assertEquals(other, SettingsFile.import("""{"app":"${SettingsFile.APP}","version":1,"settings":{}}""", other, emptySet()))
    }
}
