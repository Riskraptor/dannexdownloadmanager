package ke.co.kavangi.dannex.browser

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn

/** Settings → Browser (docs/phone-browser.md lists each with its default). */
data class BrowserSettings(
    val engine: SearchEngine = SearchEngine.DUCKDUCKGO,
    /** Pages of history and bookmarks offered while typing. */
    val suggest: Boolean = true,
    /** The shield is up (everywhere but on the sites it was lowered for). */
    val shield: Boolean = true,
    /** The places ads left empty are closed up too. */
    val shieldHides: Boolean = true,
    /** Pages made dark with the app's dark look, where a site has none of its own. */
    val darkPages: Boolean = false,
    /** The letters' size of pages, in percent. */
    val textSize: Int = 100,
    val history: Boolean = true,
    /** How long history is kept, in days (0: until it is cleared). */
    val historyDays: Int = 90,
    /** The tabs of the last time come back. */
    val keepTabs: Boolean = true,
    /** Cookies and what sites keep are cleared each time the app is opened anew. */
    val forgetSites: Boolean = false,
    /** Tabs as a list rather than as pictures. */
    val tabsAsList: Boolean = false,
    /** When the shield's lists were last brought up to date, for Settings' line. */
    val listsAt: Long = 0,
) {
    /** As on the first day (when the shield's lists came is no setting). */
    fun reset() = BrowserSettings(listsAt = listsAt)

    companion object {
        val TEXT_SIZES = listOf(75, 85, 100, 115, 130, 150, 175, 200)
        val HISTORY_DAYS = listOf(0, 7, 30, 90, 365)
    }
}

private val Context.ddmBrowser: DataStore<Preferences> by preferencesDataStore(name = "browser")

/** The browser's settings in a file of their own; a key missing or of another time reads as its default. */
class BrowserSettingsStore(private val context: Context, scope: CoroutineScope) {
    private object K {
        val engine = stringPreferencesKey("engine")
        val suggest = booleanPreferencesKey("suggest")
        val shield = booleanPreferencesKey("shield")
        val shieldHides = booleanPreferencesKey("shield_hides")
        val darkPages = booleanPreferencesKey("dark_pages")
        val textSize = intPreferencesKey("text_size")
        val history = booleanPreferencesKey("history")
        val historyDays = intPreferencesKey("history_days")
        val keepTabs = booleanPreferencesKey("keep_tabs")
        val forgetSites = booleanPreferencesKey("forget_sites")
        val tabsAsList = booleanPreferencesKey("tabs_as_list")
        val listsAt = longPreferencesKey("lists_at")
    }

    val flow: StateFlow<BrowserSettings> = context.ddmBrowser.data.map(::read).stateIn(scope, SharingStarted.Eagerly, BrowserSettings())

    suspend fun current(): BrowserSettings = read(context.ddmBrowser.data.first())

    suspend fun update(change: (BrowserSettings) -> BrowserSettings) {
        context.ddmBrowser.edit { p -> write(p, change(read(p))) }
    }

    companion object {
        fun read(p: Preferences): BrowserSettings {
            val d = BrowserSettings()
            return BrowserSettings(
                engine = p[K.engine]?.let { SearchEngine.of(it) } ?: d.engine,
                suggest = p[K.suggest] ?: d.suggest,
                shield = p[K.shield] ?: d.shield,
                shieldHides = p[K.shieldHides] ?: d.shieldHides,
                darkPages = p[K.darkPages] ?: d.darkPages,
                textSize = (p[K.textSize] ?: d.textSize).coerceIn(50, 300),
                history = p[K.history] ?: d.history,
                historyDays = (p[K.historyDays] ?: d.historyDays).coerceIn(0, 3_650),
                keepTabs = p[K.keepTabs] ?: d.keepTabs,
                forgetSites = p[K.forgetSites] ?: d.forgetSites,
                tabsAsList = p[K.tabsAsList] ?: d.tabsAsList,
                listsAt = p[K.listsAt] ?: d.listsAt,
            )
        }

        fun write(p: MutablePreferences, s: BrowserSettings) {
            p[K.engine] = s.engine.id
            p[K.suggest] = s.suggest
            p[K.shield] = s.shield
            p[K.shieldHides] = s.shieldHides
            p[K.darkPages] = s.darkPages
            p[K.textSize] = s.textSize
            p[K.history] = s.history
            p[K.historyDays] = s.historyDays
            p[K.keepTabs] = s.keepTabs
            p[K.forgetSites] = s.forgetSites
            p[K.tabsAsList] = s.tabsAsList
            p[K.listsAt] = s.listsAt
        }
    }
}
