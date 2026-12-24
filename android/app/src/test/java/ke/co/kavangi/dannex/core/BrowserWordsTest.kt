package ke.co.kavangi.dannex.core

import android.content.Context
import android.content.pm.PackageInfo
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowWebView

/** The browser engine is loaded to ask its words once, not at each start of the app. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [24, 34], application = android.app.Application::class)
class BrowserWordsTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private var asked = 0

    private fun words(answer: String?) = BrowserWords.of(context) {
        asked++
        answer
    }

    @Test
    fun the_words_are_asked_for_once() {
        assertEquals("Mozilla/5.0 one", words("Mozilla/5.0 one"))
        assertEquals("Mozilla/5.0 one", words("Mozilla/5.0 two"))
        assertEquals(1, asked)
    }

    @Test
    @Config(sdk = [34])
    fun an_updated_engine_is_asked_again() {
        fun engine(version: String) = ShadowWebView.setCurrentWebViewPackage(
            PackageInfo().apply {
                packageName = "com.google.android.webview"
                versionName = version
            },
        )
        engine("140.0")
        words("Mozilla/5.0 one")
        engine("141.0")
        assertEquals("Mozilla/5.0 two", words("Mozilla/5.0 two"))
        assertEquals(2, asked)
    }

    @Test
    fun an_engine_that_doesnt_start_is_not_remembered() {
        assertTrue(words(null).startsWith("Mozilla/5.0 (Linux; Android "))
        assertEquals("Mozilla/5.0 one", words("Mozilla/5.0 one"))
    }
}
