package ke.co.kavangi.dannex.queues

import android.app.AlarmManager
import android.app.Application
import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import androidx.work.WorkManager
import androidx.work.testing.WorkManagerTestInitHelper
import ke.co.kavangi.dannex.downloads.BootReceiver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowAlarmManager

/** A queue's hour comes on the minute where Android allows it, and while the phone lies asleep in any case. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class QueueAlarmTest {
    private val app: Application = ApplicationProvider.getApplicationContext()
    private val alarms = shadowOf(app.getSystemService(AlarmManager::class.java))
    private val now = System.currentTimeMillis()
    private val hour = 3_600_000L

    @Before
    fun up() {
        WorkManagerTestInitHelper.initializeTestWorkManager(app)
        QueueAlarm.forget()
    }

    private fun work() = WorkManager.getInstance(app).getWorkInfosForUniqueWork("ddm-schedule").get().count { !it.state.isFinished }

    @Test
    fun allowed_it_comes_on_the_minute_and_the_newer_hour_replaces_the_older() {
        ShadowAlarmManager.setCanScheduleExactAlarms(true)
        QueueAlarm.set(app, now + 2 * hour, now)
        QueueAlarm.set(app, now + hour, now)
        val a = alarms.scheduledAlarms.single()
        assertEquals(AlarmManager.RTC_WAKEUP, a.type)
        assertEquals(now + hour, a.triggerAtMs)
        assertTrue(a.isAllowWhileIdle)
        assertEquals("exact: no window", 0L, a.windowLengthMs)
        val heard = shadowOf(a.operation).savedIntent
        assertEquals(BootReceiver::class.java.name, heard.component!!.className)
        assertTrue(heard.action in BootReceiver.HEARD)
        assertEquals("and one request stands by", 1, work())
    }

    @Test
    fun not_allowed_it_still_comes_if_some_minutes_late() {
        ShadowAlarmManager.setCanScheduleExactAlarms(false)
        assertFalse(QueueAlarm.exactAllowed(app))
        QueueAlarm.set(app, now + hour, now)
        val a = alarms.scheduledAlarms.single()
        assertTrue(a.isAllowWhileIdle)
        assertEquals(now + hour, a.triggerAtMs)
        assertTrue("not exact", a.windowLengthMs != 0L)
        assertEquals(1, work())
    }

    @Test
    fun once_allowed_the_same_hour_is_asked_for_again() {
        ShadowAlarmManager.setCanScheduleExactAlarms(false)
        QueueAlarm.set(app, now + hour, now)
        ShadowAlarmManager.setCanScheduleExactAlarms(true)
        QueueAlarm.set(app, now + hour, now)
        assertEquals(0L, alarms.scheduledAlarms.single().windowLengthMs)
    }

    @Test
    fun nothing_waits_nothing_wakes() {
        ShadowAlarmManager.setCanScheduleExactAlarms(true)
        QueueAlarm.set(app, now + hour, now)
        QueueAlarm.set(app, null, now)
        assertEquals(0, alarms.scheduledAlarms.size)
        assertEquals(0, work())
    }

    @Test
    @Config(sdk = [29])
    fun before_android_12_nobody_has_to_allow_it() {
        assertTrue(QueueAlarm.exactAllowed(app))
        QueueAlarm.set(app, now + hour, now)
        // The work library has an alarm of its own on these versions: only ours counts.
        val ours = alarms.scheduledAlarms.single { shadowOf(it.operation).savedIntent.action == QueueAlarm.ACTION_HOUR }
        assertEquals(0L, ours.windowLengthMs)
    }

    @Test
    fun what_lets_the_transfers_start_behind_another_app() {
        assertTrue("an exact alarm", BootReceiver.letsIn(QueueAlarm.ACTION_HOUR, 35, true))
        assertFalse("another one isn't enough", BootReceiver.letsIn(QueueAlarm.ACTION_HOUR, 35, false))
        assertTrue(BootReceiver.letsIn(Intent.ACTION_BOOT_COMPLETED, 34, false))
        assertFalse("not from Android 15 on", BootReceiver.letsIn(Intent.ACTION_BOOT_COMPLETED, 35, true))
        assertTrue(BootReceiver.letsIn(Intent.ACTION_TIMEZONE_CHANGED, 35, false))
        assertFalse(BootReceiver.letsIn(Intent.ACTION_MEDIA_MOUNTED, 35, true))
    }
}
