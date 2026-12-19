package ke.co.kavangi.dannex.data

import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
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
 * target that is a computer this phone hasn't paired goes back to Ask.
 */
object SettingsFile {
    const val APP = "dannex-android-settings"
    const val VERSION = 1

    /** Keys that stay on this phone. */
    private val LOCAL = setOf(
        "folder_uri", "folder_label", "received_uri", "received_label", "kind_folders", "torrent_uri", "torrent_label", "new_queue",
        "asked_torrent_default", "asked_battery", "asked_phone", "welcome_done", "setup_hidden",
    )

    private val json = Json { prettyPrint = true }

    /** The keys a settings file may hold, with their values' types (from the defaults). */
    private fun known(): Map<String, Any> {
        val p = mutablePreferencesOf()
        SettingsStore.write(p, Settings())
        return p.asMap().mapKeys { it.key.name }.filterKeys { it !in LOCAL }
    }

    fun export(s: Settings): String {
        val p = mutablePreferencesOf()
        SettingsStore.write(p, s)
        val obj = buildJsonObject {
            put("app", APP)
            put("version", VERSION)
            put(
                "settings",
                buildJsonObject {
                    p.asMap().entries.sortedBy { it.key.name }.forEach { (k, v) ->
                        if (k.name in LOCAL) return@forEach
                        when (v) {
                            is Boolean -> put(k.name, v)
                            is Int -> put(k.name, v)
                            is String -> put(k.name, v)
                        }
                    }
                },
            )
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
        val p = mutablePreferencesOf()
        SettingsStore.write(p, current)
        val types = known()
        for ((name, v) in values) {
            val prim = v as? JsonPrimitive ?: continue
            when (types[name] ?: continue) {
                is Boolean -> prim.booleanOrNull?.let { p[booleanPreferencesKey(name)] = it }
                is Int -> prim.intOrNull?.let { p[intPreferencesKey(name)] = it }
                is String -> if (prim.isString) p[stringPreferencesKey(name)] = prim.content
            }
        }
        val read = SettingsStore.read(p)
        fun known(t: String) = t == ShareTarget.ASK || t == ShareTarget.PHONE || t in computers
        return read.copy(
            targets = read.targets.mapValues { (_, t) -> if (known(t)) t else ShareTarget.ASK },
            shareTarget = if (known(read.shareTarget)) read.shareTarget else ShareTarget.ASK,
        )
    }
}
