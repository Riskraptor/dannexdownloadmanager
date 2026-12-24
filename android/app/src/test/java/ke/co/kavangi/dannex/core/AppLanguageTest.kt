package ke.co.kavangi.dannex.core

import android.content.Context
import android.content.res.Configuration
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.util.Locale

/** The app's language: DDM's own below Android 13, and the same digits in every text. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class AppLanguageTest {
    private val app = ApplicationProvider.getApplicationContext<Context>()

    private fun phone(tag: String): Context =
        app.createConfigurationContext(Configuration(app.resources.configuration).apply { setLocale(Locale.forLanguageTag(tag)) })

    private fun files(c: Context, n: Int) = c.resources.getQuantityString(R.plurals.files_count, n, n)

    @Test
    fun counts_have_the_digits_of_sizes() {
        val arabic = phone("ar-EG")
        val screen = AppLanguage.wrap(arabic)
        assertTrue(files(screen, 25), "25" in files(screen, 25))
        assertTrue(Formats(screen).size(25L shl 20), "25" in Formats(screen).size(25L shl 20))
        assertEquals("the texts stay Arabic", files(arabic, 25).filter { it.isLetter() }, files(screen, 25).filter { it.isLetter() })
        assertEquals("ar", screen.resources.configuration.locales[0].language)
        assertEquals(android.view.View.LAYOUT_DIRECTION_RTL, screen.resources.configuration.layoutDirection)
        for (tag in listOf("fa", "bn", "mr", "my", "ne")) assertTrue(tag, "25" in files(AppLanguage.wrap(phone(tag)), 25))
    }

    @Test
    fun a_language_with_these_digits_is_left_alone() {
        val german = phone("de")
        assertSame(german, AppLanguage.wrap(german))
    }

    @Test
    fun large_letters_and_a_turned_phone_get_through() {
        RuntimeEnvironment.setQualifiers("ar-rEG-w900dp-night")
        RuntimeEnvironment.setFontScale(1.5f)
        val screen = AppLanguage.wrap(app)
        val now = screen.resources.configuration
        assertNotSame("in digits of its own", app, screen)
        assertEquals(1.5f, now.fontScale)
        assertEquals(900, now.screenWidthDp)
        assertEquals(Configuration.UI_MODE_NIGHT_YES, now.uiMode and Configuration.UI_MODE_NIGHT_MASK)
    }

    @Test
    @Config(sdk = [31])
    fun the_chosen_language_reaches_screens_and_notifications_below_android_13() {
        val words = AppLanguage.Words()
        val before = words.of(app, app.resources)
        assertSame("nothing chosen", app.resources, before)
        assertTrue(AppLanguage.set(app, "de"))
        try {
            assertEquals("de", AppLanguage.wrap(app).resources.configuration.locales[0].language)
            val german = words.of(app, app.resources)
            assertNotSame(before, german)
            assertEquals("de", german.configuration.locales[0].language)
            assertSame("made once", german, words.of(app, app.resources))
        } finally {
            AppLanguage.set(app, "")
        }
        assertSame(app.resources, words.of(app, app.resources))
    }
}
