package ke.co.kavangi.dannex.core

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowActivityManager

/** Whether the phone stopped the app in the middle of its downloads, and when it is said. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28, 34], application = android.app.Application::class)
class LastStopTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private var time = 10_000_000_000L
    private var boots = 5L

    /** The app started: as DdmApp does, it looks first. */
    private fun start() = LastStop(context, { time }, { boots }).apply { look() }

    private val mark = LastStop.Mark(at = 1_000_000, count = 2, boot = 5)
    private fun judge(
        now: Long = 2_000_000, boot: Long = 5, updatedAt: Long = 0, crashed: Boolean = false, exits: List<LastStop.Exit>? = emptyList(),
    ) = LastStop.judge(mark, now, boot, updatedAt, crashed, exits)

    @Test
    fun a_battery_savers_stop_is_told() {
        for (why in listOf(
            ApplicationExitInfo.REASON_USER_REQUESTED, ApplicationExitInfo.REASON_SIGNALED,
            ApplicationExitInfo.REASON_OTHER, ApplicationExitInfo.REASON_UNKNOWN, ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE,
        )) {
            assertEquals("reason $why", Stopped(1_000_000, 2), judge(exits = listOf(LastStop.Exit(1_010_000, why))))
        }
        assertNotNull("Android says nothing of it", judge(exits = emptyList()))
        assertNotNull("an Android that keeps no account", judge(exits = null))
    }

    @Test
    fun what_isnt_the_phones_doing_is_not() {
        assertNull("the phone restarted", judge(boot = 6))
        assertNull("the app was updated", judge(updatedAt = 1_005_000))
        assertNull("it crashed", judge(crashed = true))
        assertNull("it was back at once", judge(now = 1_000_000 + LastStop.GAP - 1))
        for (why in listOf(
            ApplicationExitInfo.REASON_CRASH, ApplicationExitInfo.REASON_CRASH_NATIVE, ApplicationExitInfo.REASON_ANR,
            ApplicationExitInfo.REASON_LOW_MEMORY, ApplicationExitInfo.REASON_EXIT_SELF, ApplicationExitInfo.REASON_PERMISSION_CHANGE,
        )) {
            assertNull("reason $why", judge(exits = listOf(LastStop.Exit(1_010_000, why))))
        }
    }

    @Test
    fun the_end_of_the_run_that_was_downloading_counts_not_a_later_ones() {
        // Newest first, as Android gives them: killed while it downloaded, then started for a
        // moment and crashed; and an old crash from before.
        val exits = listOf(
            LastStop.Exit(1_500_000, ApplicationExitInfo.REASON_CRASH),
            LastStop.Exit(1_015_000, ApplicationExitInfo.REASON_USER_REQUESTED),
            LastStop.Exit(300_000, ApplicationExitInfo.REASON_CRASH),
        )
        assertNotNull(judge(exits = exits))
        assertNull(judge(exits = listOf(exits[1].copy(at = 1_500_000), exits[0].copy(at = 1_015_000))))
    }

    @Test
    fun a_stop_is_told_once_the_app_is_back_and_until_it_is_seen() {
        val first = start()
        assertNull(first.stopped.value)
        first.beat(2)
        time += LastStop.EVERY
        first.beat(3)
        val last = time
        time += 3_600_000
        // Back by itself in the background, then opened: still there to tell.
        assertEquals(Stopped(last, 3), start().stopped.value)
        val opened = start()
        assertEquals(Stopped(last, 3), opened.stopped.value)
        opened.seen(days = 7)
        assertNull(opened.stopped.value)
        assertNull(start().stopped.value)
        // Not again within the week; after it, yes.
        opened.beat(1)
        time += 3_600_000
        assertNull(start().stopped.value)
        time += 7 * 86_400_000L
        val later = start()
        assertNull("the quiet week's stop isn't kept for after it", later.stopped.value)
        later.beat(1)
        time += 3_600_000
        assertNotNull(start().stopped.value)
    }

    @Test
    fun transfers_that_ended_leave_nothing_to_tell() {
        start().apply {
            beat(1)
            ended()
        }
        time += 3_600_000
        assertNull(start().stopped.value)
    }

    @Test
    fun the_apps_own_crash_is_not_the_phones() {
        start().apply {
            beat(1)
            crashing()
        }
        time += 3_600_000
        assertNull(start().stopped.value)
    }

    @Test
    @Config(sdk = [34])
    fun androids_own_account_is_asked() {
        start().beat(1)
        val am = shadowOf(context.getSystemService(ActivityManager::class.java))
        am.addApplicationExitInfo(
            ShadowActivityManager.ApplicationExitInfoBuilder.newBuilder()
                .setProcessName(context.packageName).setTimestamp(time + 1_000).setReason(ApplicationExitInfo.REASON_CRASH).build(),
        )
        time += 3_600_000
        assertNull(start().stopped.value)
    }
}
