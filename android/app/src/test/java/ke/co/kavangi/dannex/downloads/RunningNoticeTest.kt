package ke.co.kavangi.dannex.downloads

import android.app.Notification
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the transfers' notification says while nothing can run: what it waits for, with no bar going round. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class RunningNoticeTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val notices = Notices(context)

    private fun Notification.title() = extras.getCharSequence(Notification.EXTRA_TITLE).toString()

    @Test
    fun waiting_is_said_calmly() {
        val n = notices.active(0, 0, 0, 0, 0, waiting = setOf(Hold.WIFI))
        assertEquals(context.getString(R.string.status_waiting_wifi), n.title())
        assertFalse(n.extras.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE))
        assertEquals(0, n.extras.getInt(Notification.EXTRA_PROGRESS_MAX))
    }

    @Test
    fun running_shows_how_far() {
        val n = notices.active(2, 0, 1_000, 250, 1_000)
        assertEquals(1000, n.extras.getInt(Notification.EXTRA_PROGRESS_MAX))
        assertEquals(250, n.extras.getInt(Notification.EXTRA_PROGRESS))
        assertTrue(notices.active(1, 0, 1_000, 250, 0).extras.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE))
    }
}
