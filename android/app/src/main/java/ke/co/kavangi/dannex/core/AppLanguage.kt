package ke.co.kavangi.dannex.core

import android.app.LocaleManager
import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import androidx.core.os.ConfigurationCompat
import ke.co.kavangi.dannex.R
import org.xmlpull.v1.XmlPullParser
import java.text.DecimalFormatSymbols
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
        return kept(context)
    }

    /** What is chosen as DDM itself keeps it: below Android 13 only, which it speaks for there. */
    private fun kept(context: Context): String =
        if (Build.VERSION.SDK_INT >= 33) "" else context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "").orEmpty()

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

    /**
     * [base] for one of DDM's screens (an activity's attachBaseContext): below Android 13 in the
     * chosen language, and everywhere with the digits 0 to 9 ([latin]). Only the language is set
     * over what [base] says: a turned phone, large letters and the dark look still get through.
     */
    fun wrap(base: Context): Context = over(base, base.resources)?.let(base::createConfigurationContext) ?: base

    /** What [wrap] sets over [now], or null when it is right as it is. */
    private fun over(context: Context, now: Resources): Configuration? {
        val phones = ConfigurationCompat.getLocales(now.configuration).let { l -> List(l.size()) { l[it]!! } }.ifEmpty { listOf(Locale.getDefault()) }
        val chosen = kept(context)
        val wanted = (if (chosen.isEmpty()) phones else listOf(Locale.forLanguageTag(chosen))).map(::latin).distinct()
        if (chosen.isNotEmpty()) Locale.setDefault(wanted[0])
        if (wanted == phones) return null
        return Configuration().apply {
            fontScale = 0f // Not set: the phone's.
            if (Build.VERSION.SDK_INT >= 24) setLocales(LocaleList(*wanted.toTypedArray())) else setLocale(wanted[0])
        }
    }

    /**
     * [locale] with the digits 0 to 9, as DDM writes every size, speed and time ([Formats]):
     * without it the counts in Arabic's, Persian's and a few more languages' texts have digits of
     * their own beside those. Below Android 10 as it is: older ones take the wish for digits for
     * another country's language, and would show English.
     */
    fun latin(locale: Locale): Locale =
        if (Build.VERSION.SDK_INT < 29 || DecimalFormatSymbols.getInstance(locale).zeroDigit == '0') locale
        else Locale.Builder().setLocale(locale).setUnicodeLocaleKeyword("nu", "latn").build()

    /** The app's own texts, outside its screens (notifications, the widget): as [wrap] makes a screen's. */
    class Words {
        private var key: List<Any>? = null
        private var made: Resources? = null

        /** [now]'s texts for [app]; made again when the phone's or the chosen language changed. */
        @Synchronized
        fun of(app: Context, now: Resources): Resources {
            val asks = listOf(now, ConfigurationCompat.getLocales(now.configuration), kept(app))
            made?.takeIf { key == asks }?.let { return it }
            val new = over(app, now)?.let { app.createConfigurationContext(it).resources } ?: now
            key = asks
            made = new
            return new
        }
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
