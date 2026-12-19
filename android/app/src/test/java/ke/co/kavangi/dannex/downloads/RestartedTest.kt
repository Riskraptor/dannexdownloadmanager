package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.transfer.Uploads
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The phone restarted: what ran goes on, or waits when Settings says so; and how long a send keeps the phone awake. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class RestartedTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val waits = Settings(resumeAfterReboot = false)
    private val goesOn = Settings(resumeAfterReboot = true)

    @Test
    fun only_the_first_start_after_a_restart_holds_what_ran() {
        assertFalse("the app's very first start", Restarted(context, 4).waits(waits))
        assertFalse("started again, the phone still on", Restarted(context, 4).waits(waits))
        val first = Restarted(context, 5)
        assertTrue(first.waits(waits))
        assertFalse("Settings: go on after a restart", first.waits(goesOn))
        // Opened again later (Android 15 announces the restart once more then): what was resumed stays so.
        assertFalse(Restarted(context, 5).waits(waits))
    }

    @Test
    fun a_computer_that_is_off_doesnt_keep_the_phone_awake() {
        assertTrue(Uploads.worthStaying(failures = 0, asks = 0))
        assertTrue(Uploads.worthStaying(failures = 11, asks = 0))
        assertFalse(Uploads.worthStaying(failures = 12, asks = 0))
        assertFalse(Uploads.worthStaying(failures = 0, asks = 15))
    }
}
