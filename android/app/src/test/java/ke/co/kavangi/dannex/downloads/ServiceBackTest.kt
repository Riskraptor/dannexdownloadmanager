package ke.co.kavangi.dannex.downloads

import android.app.ActivityManager
import android.content.ComponentName
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowSystemClock
import java.time.Duration

/** When the transfers' service may come to the front although no screen of the app shows. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ServiceBackTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    @Suppress("DEPRECATION")
    private fun running(name: String, front: Boolean = false, again: Long = 0) =
        shadowOf(context.getSystemService(ActivityManager::class.java)).setServices(
            listOf(
                ActivityManager.RunningServiceInfo().apply {
                    service = ComponentName(context, name)
                    foreground = front
                    restarting = again
                },
            ),
        )

    private val ours = "androidx.work.impl.foreground.SystemForegroundService"

    /** Each test begins without a moment let in by another: the clock starts again, the field stays. */
    @Before
    fun forget() {
        TransfersWorker.letIn = 0
    }

    @Test
    fun the_service_android_brought_back_is_taken_over() {
        assertFalse(TransfersWorker.mayFromBehind(context))
        running(ours, front = true)
        assertTrue("back with its old notification", TransfersWorker.mayFromBehind(context))
        running(ours, again = 5_000)
        assertTrue("about to be back", TransfersWorker.mayFromBehind(context))
        running(ours)
        assertFalse("there, but not in front", TransfersWorker.mayFromBehind(context))
        running("androidx.work.impl.background.systemjob.SystemJobService", again = 5_000)
        assertFalse("another service", TransfersWorker.mayFromBehind(context))
    }

    @Test
    fun a_moment_after_the_last_screen_it_may_still_start() {
        TransfersWorker.letInForAMoment()
        assertTrue(TransfersWorker.mayFromBehind(context))
        ShadowSystemClock.advanceBy(Duration.ofSeconds(9))
        assertFalse(TransfersWorker.mayFromBehind(context))
    }
}
