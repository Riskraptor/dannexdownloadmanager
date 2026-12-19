package ke.co.kavangi.dannex.core

import android.app.Application
import android.app.AlarmManager
import android.os.SystemClock
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper
import ke.co.kavangi.dannex.downloads.BootReceiver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The schedule's hour comes while the phone lies asleep too: an alarm that Doze lets through. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class ScheduleAlarmTest {
    @Test
    fun the_hour_wakes_a_sleeping_phone() {
        val app: Application = ApplicationProvider.getApplicationContext()
        WorkManagerTestInitHelper.initializeTestWorkManager(app)
        val alarms = shadowOf(app.getSystemService(AlarmManager::class.java))
        Schedule.wakeIn(app, 60 * 60_000)
        Schedule.wakeIn(app, 30 * 60_000)
        assertEquals("the newer hour in place of the older", 1, alarms.scheduledAlarms.size)
        val a = alarms.scheduledAlarms.single()
        assertEquals(AlarmManager.ELAPSED_REALTIME_WAKEUP, a.type)
        assertTrue(a.isAllowWhileIdle)
        assertTrue(a.triggerAtMs - SystemClock.elapsedRealtime() in 29 * 60_000L..30 * 60_000L)
        val heard = shadowOf(a.operation).savedIntent
        assertEquals(BootReceiver::class.java.name, heard.component!!.className)
        assertTrue(heard.action in BootReceiver.HEARD)
    }
}
