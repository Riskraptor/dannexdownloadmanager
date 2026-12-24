package ke.co.kavangi.dannex.data

import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import ke.co.kavangi.dannex.browser.BrowserSettings
import ke.co.kavangi.dannex.browser.BrowserSettingsStore
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put

/**
 * Settings → Privacy and data → Export and Import: the settings as a small JSON file, to keep or
 * to carry to another phone. Folders aren't in it (a folder's permission belongs to this phone
 * and this install), nor its queues but the main one's hours, nor what was asked once; a share
 * target that is a computer this phone hasn't paired goes back to Ask. The browser's settings are
 * a part of their own; what it holds (tabs, history, bookmarks) isn't a setting.
 */
object SettingsFile {
    const val APP = "dannex-android-settings"
    const val VERSION = 1

    /** Keys that stay on this phone. */
    private val LOCAL = setOf(
        "folder_uri", "folder_label", "received_uri", "received_label", "kind_folders", "torrent_uri", "torrent_label", "new_queue",
        "asked_torrent_default", "asked_battery", "asked_phone", "welcome_done", "setup_hidden", "lists_at",
    )

    private val json = Json { prettyPrint = true }

    /** The keys a settings file may hold, with their values' types (from the defaults). */
    private fun known(defaults: Preferences): Map<String, Any> = defaults.asMap().mapKeys { it.key.name }.filterKeys { it !in LOCAL }

    private fun written(p: Preferences) = buildJsonObject {
        p.asMap().entries.sortedBy { it.key.name }.forEach { (k, v) ->
            if (k.name in LOCAL) return@forEach
            when (v) {
                is Boolean -> put(k.name, v)
                is Int -> put(k.name, v)
                is String -> put(k.name, v)
            }
        }
    }

    /** What [values] holds of [types], put in [p]; the rest is left out. */
    private fun take(values: JsonObject, types: Map<String, Any>, p: MutablePreferences) {
        for ((name, v) in values) {
            val prim = v as? JsonPrimitive ?: continue
            when (types[name] ?: continue) {
                is Boolean -> prim.booleanOrNull?.let { p[booleanPreferencesKey(name)] = it }
                is Int -> prim.intOrNull?.let { p[intPreferencesKey(name)] = it }
                is String -> if (prim.isString) p[stringPreferencesKey(name)] = prim.content
            }
        }
    }

    private fun prefs(s: Settings) = mutablePreferencesOf().also { SettingsStore.write(it, s) }
    private fun prefs(b: BrowserSettings) = mutablePreferencesOf().also { BrowserSettingsStore.write(it, b) }

    fun export(s: Settings, browser: BrowserSettings): String {
        val obj = buildJsonObject {
            put("app", APP)
            put("version", VERSION)
            put("settings", written(prefs(s)))
            put("browser", written(prefs(browser)))
        }
        return json.encodeToString(JsonObject.serializer(), obj)
    }

    /** Why a file can't be imported. */
    class NotSettings(message: String) : Exception(message)

    /**
     * [current] with what the file [text] holds: unknown keys and values of the wrong type are
     * left out, every value kept within its range, this phone's folders kept as they are.
     */
    fun import(text: String, current: Settings, computers: Set<String>): Settings {
        val root = runCatching { Json.parseToJsonElement(text).jsonObject }.getOrNull() ?: throw NotSettings("not JSON")
        if ((root["app"] as? JsonPrimitive)?.content != APP) throw NotSettings("not a Dannex settings file")
        val version = (root["version"] as? JsonPrimitive)?.intOrNull ?: throw NotSettings("no version")
        if (version > VERSION) throw NotSettings("made by a newer Dannex")
        val values = runCatching { root["settings"]!!.jsonObject }.getOrNull() ?: throw NotSettings("no settings")
        val p = prefs(current)
        take(values, known(prefs(Settings())), p)
        val read = SettingsStore.read(p)
        fun known(t: String) = t == ShareTarget.ASK || t == ShareTarget.PHONE || t in computers
        return read.copy(
            targets = read.targets.mapValues { (_, t) -> if (known(t)) t else ShareTarget.ASK },
            shareTarget = if (known(read.shareTarget)) read.shareTarget else ShareTarget.ASK,
        )
    }

    /** The browser's part of the file [text], read the same way; a file without one changes nothing of it. */
    fun importBrowser(text: String, current: BrowserSettings): BrowserSettings {
        val values = runCatching { Json.parseToJsonElement(text).jsonObject["browser"]!!.jsonObject }.getOrNull() ?: return current
        val p = prefs(current)
        take(values, known(prefs(BrowserSettings())), p)
        return BrowserSettingsStore.read(p)
    }
}
