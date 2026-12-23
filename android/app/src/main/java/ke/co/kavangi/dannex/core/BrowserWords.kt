package ke.co.kavangi.dannex.core

import android.content.Context
import android.os.Build
import android.webkit.WebSettings
import android.webkit.WebView

/**
 * What the phone's browser says of itself (its User-Agent), so sites answer DDM as they answer
 * the browser. Asking Android for it loads the whole browser engine into the app, some 70 MB and
 * a process of its own, and a small phone ends what is large in the background first: the words
 * are kept, and asked for again only once the engine or Android itself was updated.
 */
object BrowserWords {
    fun of(context: Context, ask: (Context) -> String? = WebSettings::getDefaultUserAgent): String {
        val kept = context.getSharedPreferences("browser", Context.MODE_PRIVATE)
        val engine = engine(context)
        kept.getString(WORDS, null)?.takeIf { kept.getString(ENGINE, null) == engine }?.let { return it }
        val words = runCatching { ask(context) }.getOrNull()?.takeIf { it.isNotBlank() } ?: return unknown()
        kept.edit().putString(ENGINE, engine).putString(WORDS, words).apply()
        return words
    }

    /** The engine and the Android it runs on, each with its version. Asking this loads nothing. */
    private fun engine(context: Context): String {
        val engines = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            listOfNotNull(runCatching { WebView.getCurrentWebViewPackage() }.getOrNull())
        } else {
            ENGINES.mapNotNull { runCatching { context.packageManager.getPackageInfo(it, 0) }.getOrNull() }
        }
        return (engines.map { "${it.packageName} ${it.versionName}" } + Build.FINGERPRINT).joinToString()
    }

    /** A phone without the engine, or with one that doesn't start. */
    private fun unknown() = "Mozilla/5.0 (Linux; Android ${Build.VERSION.RELEASE}; ${Build.MODEL}) " +
        "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"

    /** What may be the engine on Android 6 and 7, which don't say which one is. */
    private val ENGINES = listOf("com.google.android.webview", "com.android.webview", "com.android.chrome")

    private const val ENGINE = "engine"
    private const val WORDS = "words"
}
