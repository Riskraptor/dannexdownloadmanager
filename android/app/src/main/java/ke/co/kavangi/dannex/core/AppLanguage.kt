package ke.co.kavangi.dannex.core

import android.app.LocaleManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import ke.co.kavangi.dannex.R
import org.xmlpull.v1.XmlPullParser
import java.util.Locale

/**
 * The app's own language (Settings → Appearance → Language), apart from the phone's: Android 13
 * and later keep it themselves (and show it in the phone's settings too); older ones get each of
 * DDM's screens made in it ([wrap]), the choice kept here.
 */
object AppLanguage {
    private const val PREFS = "app_language"
    private const val KEY = "tag"

    /** The chosen language's tag (`de`, `pt-BR`), or empty for the phone's. */
    fun current(context: Context): String {
        if (Build.VERSION.SDK_INT >= 33) {
            val lm = context.getSystemService(LocaleManager::class.java)
            return lm?.applicationLocales?.takeIf { !it.isEmpty }?.get(0)?.toLanguageTag().orEmpty()
        }
        return context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "").orEmpty()
    }

    /**
     * [tag] chosen (empty: the phone's). Android 13 and later change every screen at once; older
     * ones answer true, and the caller recreates its screen.
     */
    fun set(context: Context, tag: String): Boolean {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, tag).apply()
        if (Build.VERSION.SDK_INT >= 33) {
            context.getSystemService(LocaleManager::class.java)?.applicationLocales =
                if (tag.isEmpty()) LocaleList.getEmptyLocaleList() else LocaleList.forLanguageTags(tag)
            return false
        }
        return true
    }

    /** Below Android 13: [base] in the chosen language (an activity's attachBaseContext). */
    fun wrap(base: Context): Context {
        if (Build.VERSION.SDK_INT >= 33) return base
        val tag = base.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "").orEmpty()
        if (tag.isEmpty()) return base
        val config = Configuration(base.resources.configuration)
        val locale = Locale.forLanguageTag(tag)
        Locale.setDefault(locale)
        if (Build.VERSION.SDK_INT >= 24) config.setLocales(LocaleList(locale)) else @Suppress("DEPRECATION") { config.locale = locale }
        config.setLayoutDirection(locale)
        return base.createConfigurationContext(config)
    }

    /** The languages DDM is in (its locales_config), as tags, English first. */
    fun available(context: Context): List<String> = runCatching {
        val out = mutableListOf<String>()
        context.resources.getXml(R.xml.locales_config).use { p ->
            while (p.next() != XmlPullParser.END_DOCUMENT) {
                if (p.eventType == XmlPullParser.START_TAG && p.name == "locale") {
                    p.getAttributeValue("http://schemas.android.com/apk/res/android", "name")?.let(out::add)
                }
            }
        }
        out.distinct().sortedWith(compareBy<String> { it != "en" }.thenBy { it })
    }.getOrDefault(listOf("en"))

    /** [tag]'s name in its own language ("Deutsch"), as a person looks for it. */
    fun nameOf(tag: String): String {
        val l = Locale.forLanguageTag(tag)
        return l.getDisplayName(l).replaceFirstChar { if (it.isLowerCase()) it.titlecase(l) else it.toString() }
    }
}
