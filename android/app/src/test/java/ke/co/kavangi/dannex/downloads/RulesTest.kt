package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar
import java.util.TimeZone

/**
 * What a download waits for under Settings → Downloads and Network and battery: each setting
 * holds it for its own reason (said in the list), and a computer's file needs only its computer.
 */
class RulesTest {
    private val wifi = NetState(connected = true, local = true, unmetered = true)
    private val mobile = NetState(connected = true, cellular = true)
    private val abroad = mobile.copy(roaming = true)
    private val noon = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
        clear()
        set(2026, Calendar.DECEMBER, 9, 12, 0)
    }
    private val web = DownloadEntity(url = "https://example.org/a.iso", fileName = "a.iso", dir = "/x", size = 3L * 1024 * Rules.MB)
    private val sent = web.copy(computerId = "pc")

    private fun hold(item: DownloadEntity, s: Settings, net: NetState, charging: Boolean = false, free: Long? = null, reach: Boolean = true) =
        Rules.hold(item, s, Conditions(net, charging, noon, computerReachable = { reach }, free = { free }))

    @Test
    fun wifi_only_waits_for_wifi_and_off_it_doesnt() {
        assertEquals(Hold.WIFI, hold(web, Settings(wifiOnly = true), mobile))
        assertNull(hold(web, Settings(wifiOnly = true), wifi))
        assertNull(hold(web, Settings(wifiOnly = false), mobile))
        assertEquals(Hold.NETWORK, hold(web, Settings(), NetState()))
    }

    @Test
    fun roaming_waits_unless_allowed() {
        assertEquals(Hold.ROAMING, hold(web, Settings(wifiOnly = false, roaming = false), abroad))
        assertNull(hold(web, Settings(wifiOnly = false, roaming = true), abroad))
    }

    @Test
    fun a_big_file_waits_for_the_charger_when_asked() {
        val s = Settings(wifiOnly = false, chargingForBig = true, bigFileMb = 1024)
        assertEquals(Hold.CHARGER, hold(web, s, mobile, charging = false))
        assertNull(hold(web, s, mobile, charging = true))
        assertNull(hold(web.copy(size = 10 * Rules.MB), s, mobile, charging = false))
        assertNull(hold(web, s.copy(chargingForBig = false), mobile, charging = false))
    }

    @Test
    fun the_schedule_holds_until_its_hours_or_start_now() {
        val s = Settings(scheduleOn = true, scheduleStart = 60, scheduleEnd = 7 * 60)
        assertEquals(Hold.SCHEDULE, hold(web, s, wifi))
        assertNull(Rules.hold(web, s, Conditions(wifi, false, noon, ignoreSchedule = true)))
    }

    @Test
    fun a_computers_file_needs_only_its_computer() {
        val strict = Settings(wifiOnly = true, scheduleOn = true, scheduleStart = 60, scheduleEnd = 7 * 60, chargingForBig = true, bigFileMb = 1)
        assertNull(hold(sent, strict, mobile, reach = true))
        assertEquals(Hold.COMPUTER, hold(sent, strict, mobile, reach = false))
        assertEquals(Hold.COMPUTER, hold(sent, strict, NetState()))
    }

    @Test
    fun a_full_phone_waits_for_room_and_the_space_kept_free() {
        val stopped = web.copy(error = Problem.DISK_FULL.code, done = 1024 * Rules.MB)
        val s = Settings(wifiOnly = false, minFreeMb = 200)
        val need = 2L * 1024 * Rules.MB + 200 * Rules.MB
        assertEquals(Hold.SPACE, hold(stopped, s, mobile, free = need - 1))
        assertNull(hold(stopped, s, mobile, free = need))
        // Not stopped by space: never held for it (an unknown amount free is taken as enough).
        assertNull(hold(web, s, mobile, free = 0))
        assertNull(hold(stopped, s, mobile, free = null))
    }

    @Test
    fun retries_follow_the_count_and_the_wait() {
        val s = Settings(retryCount = 3, retryWaitSeconds = 0)
        val retryable = Problem.entries.first { it.retry }
        assertTrue(Rules.retries(s, retryable, 3))
        assertFalse(Rules.retries(s, retryable, 4))
        assertFalse(Rules.retries(s.copy(retryCount = 0), retryable, 1))
        Problem.entries.filter { !it.retry }.forEach { assertFalse(Rules.retries(s, it, 1)) }
        // Growing waits by default, the person's own otherwise.
        assertEquals(2_000L, Rules.retryDelay(s, 1))
        assertEquals(4_000L, Rules.retryDelay(s, 2))
        assertTrue(Rules.retryDelay(s, 20) <= 60_000L)
        assertEquals(30_000L, Rules.retryDelay(s.copy(retryWaitSeconds = 30), 7))
    }

    @Test
    fun a_hold_is_kept_and_read_back_by_its_code() {
        Hold.entries.forEach { assertEquals(it, Hold.of(it.code)) }
        assertNull(Hold.of("something else"))
    }
}
