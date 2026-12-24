package ke.co.kavangi.dannex.browser

import android.app.Application
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.ui.Opening
import ke.co.kavangi.dannex.ui.Tabs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * How links and downloads of other apps reach Dannex, asked of Android as those apps ask: a file
 * by its type goes to the sheet, a page only while the person made Dannex open web links.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class HandOverTest {
    private val app: Application get() = ApplicationProvider.getApplicationContext()

    private fun answering(url: String, type: String? = null): List<String> {
        val i = Intent(Intent.ACTION_VIEW).addCategory(Intent.CATEGORY_BROWSABLE).addCategory(Intent.CATEGORY_DEFAULT)
        if (type == null) i.data = Uri.parse(url) else i.setDataAndType(Uri.parse(url), type)
        return app.packageManager.queryIntentActivities(i, PackageManager.MATCH_DEFAULT_ONLY)
            .filter { it.activityInfo.packageName == app.packageName }.map { it.activityInfo.name.substringAfterLast('.') }
    }

    @Test
    fun other_browsers_find_dannex_for_files_and_not_for_pages() {
        for (type in listOf("application/zip", "video/mp4", "audio/mpeg", "application/octet-stream", "application/vnd.android.package-archive", "application/pdf")) {
            assertEquals(type, listOf("ShareActivity"), answering("https://example.org/file", type))
        }
        // A browser that offers other download apps leaves out those that open every page.
        assertEquals(emptyList<String>(), answering("https://example.org/"))
        assertEquals(emptyList<String>(), answering("https://example.org/", "text/html"))
    }

    @Test
    fun pages_open_in_dannex_once_the_person_wants_it_and_no_longer_when_not() {
        assertFalse(OpensLinks.on(app))
        OpensLinks.set(app, true)
        assertTrue(OpensLinks.on(app))
        assertEquals(listOf("OpensLinks"), answering("https://example.org/"))
        assertEquals(listOf("OpensLinks"), answering("http://example.org/a?b"))
        OpensLinks.set(app, false)
        assertFalse(OpensLinks.on(app))
        assertEquals(emptyList<String>(), answering("https://example.org/"))
    }

    @Test
    fun what_opens_the_app_at_a_page() {
        fun of(action: String, url: String?) = Opening.of(Intent(action, url?.let(Uri::parse)))
        assertEquals(Opening.Page("https://example.org/a"), of(Intent.ACTION_VIEW, "https://example.org/a"))
        assertNull(of(Intent.ACTION_VIEW, "content://x/1"))
        assertNull(of(Intent.ACTION_VIEW, null))
        assertEquals(Opening.Page("https://example.org/"), Opening.of(Intent(MainActivity.ACTION_BROWSE).putExtra(MainActivity.EXTRA_LINK, "https://example.org/")))
        assertEquals(Opening.Tab(Tabs.BROWSER), Opening.of(Intent(MainActivity.ACTION_BROWSE)))
    }
}
