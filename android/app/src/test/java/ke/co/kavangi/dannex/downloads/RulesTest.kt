package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * What a download waits for under Settings → Downloads and Network and battery: each setting
 * holds it for its own reason (said in the list), and a computer's file needs only its computer.
 */
class RulesTest {
    private val wifi = NetState(connected = true, local = true, unmetered = true)
    private val mobile = NetState(connected = true, cellular = true)
    private val abroad = mobile.copy(roaming = true)
    private val web = DownloadEntity(url = "https://example.org/a.iso", fileName = "a.iso", dir = "/x", size = 3L * 1024 * Rules.MB)
    private val sent = web.copy(computerId = "pc")

    private fun hold(item: DownloadEntity, s: Settings, net: NetState, charging: Boolean = false, free: Long? = null, reach: Boolean = true) =
        Rules.hold(item, s, Conditions(net, charging, computerReachable = { reach }, free = { free }))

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
    fun a_queue_that_rests_holds_what_is_in_it_and_nothing_else() {
        val resting = Conditions(wifi, false, queue = { d -> if (d.queueId == 2L) QueueTerms(hold = Hold.SCHEDULE) else null })
        assertEquals(Hold.SCHEDULE, Rules.hold(web.copy(queueId = 2), Settings(), resting))
        assertNull(Rules.hold(web, Settings(), resting))
        assertNull(Rules.hold(web.copy(queueId = 3), Settings(), resting))
    }

    @Test
    fun a_computers_file_needs_only_its_computer() {
        val strict = Settings(wifiOnly = true, chargingForBig = true, bigFileMb = 1)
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
    fun waiting_for_room_outlasts_the_network_coming_and_going() {
        val full = web.copy(error = Hold.SPACE.code, done = 1024 * Rules.MB)
        val s = Settings(wifiOnly = false, minFreeMb = 200)
        val room = 10L * 1024 * Rules.MB
        // The network gone meanwhile: still the room it waits for, so that mark stays and the
        // network's return doesn't start it only to stop it again.
        assertEquals(Hold.SPACE, hold(full, s, NetState(), free = 0))
        assertEquals(Hold.SPACE, hold(full, s.copy(wifiOnly = true), mobile, free = 0))
        assertEquals(Hold.SPACE, hold(full.copy(computerId = "pc"), s, mobile, free = 0, reach = false))
        // Its queue rests: nothing is asked of the phone's room until the queue runs again.
        assertEquals(Hold.SCHEDULE, Rules.hold(full, s, Conditions(mobile, false, queue = { QueueTerms(hold = Hold.SCHEDULE) }, free = { 0L })))
        // Room again: what else it waits for, or nothing.
        assertEquals(Hold.NETWORK, hold(full, s, NetState(), free = room))
        assertEquals(Hold.COMPUTER, hold(full.copy(computerId = "pc"), s, mobile, free = room, reach = false))
        assertNull(hold(full, s, mobile, free = room))
    }

    @Test
    fun a_file_set_aside_whole_needs_no_more_room_to_go_on() {
        // 3 GB set aside at the start, 250 MB of it written, 1.4 GB still free: all the room it needs.
        val size = web.size
        val done = 250 * Rules.MB
        assertEquals(0L, Rules.stillNeeds(size, done, onDisk = size))
        val stopped = web.copy(done = done, error = Hold.SPACE.code)
        val s = Settings(wifiOnly = false, minFreeMb = 200)
        fun at(onDisk: Long?) = Rules.hold(stopped, s, Conditions(mobile, false, free = { 1400 * Rules.MB }, onDisk = { onDisk }))
        assertNull(at(size))
        // Written only as it goes (a memory card's file), or not known: the rest is still to come.
        assertEquals(size - done, Rules.stillNeeds(size, done, onDisk = done))
        assertEquals(size - done, Rules.stillNeeds(size, done, onDisk = null))
        assertEquals(Hold.SPACE, at(done))
        assertEquals(Hold.SPACE, at(null))
        assertEquals(0L, Rules.stillNeeds(-1, done, onDisk = null))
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

    @Test
    fun a_wifi_that_wants_signing_in_holds_only_what_comes_from_the_internet() {
        val cafe = wifi.copy(portal = true, validated = false)
        assertEquals(Hold.SIGN_IN, hold(web, Settings(), cafe))
        assertNull(hold(sent, Settings(), cafe))
        // A network Android found no internet behind isn't held: it may well have the file.
        assertNull(hold(web, Settings(), wifi.copy(validated = false)))
    }

    @Test
    fun a_folder_out_of_reach_holds_until_it_is_back() {
        val lost = web.copy(error = Hold.FOLDER.code, state = ke.co.kavangi.dannex.data.DownloadState.WAITING)
        fun at(there: Boolean) = Rules.hold(lost, Settings(), Conditions(wifi, false, folder = { there }))
        assertEquals(Hold.FOLDER, at(false))
        assertNull(at(true))
        // Said of the folder first: no network changes nothing about a card that is out.
        assertEquals(Hold.FOLDER, Rules.hold(lost, Settings(), Conditions(NetState(), false, folder = { false })))
    }

    @Test
    fun a_web_page_is_tried_again_only_where_it_may_be_a_sign_in() {
        val s = Settings()
        assertFalse(Rules.retries(s, Problem.WEB_PAGE, 1, wifi))
        assertTrue(Rules.retries(s, Problem.WEB_PAGE, 1, wifi.copy(validated = false)))
        assertFalse(Rules.retries(s, Problem.WEB_PAGE, s.retryCount + 1, wifi.copy(validated = false)))
    }

    @Test
    fun a_try_that_brought_bytes_starts_the_count_again() {
        val before = web.copy(resumable = true, done = 1000, retries = 7)
        assertEquals(8, Rules.tries(before, before))
        assertEquals(1, Rules.tries(before, before.copy(done = 5000)))
        // From the beginning each time: going far doesn't make it a try that led somewhere.
        assertEquals(8, Rules.tries(before.copy(resumable = false, done = 0), before.copy(resumable = false, done = 5000)))
    }

    @Test
    fun what_a_range_answer_says() {
        assertEquals(ContentRange(100, 1234), ContentRange.of("bytes 100-199/1234"))
        assertEquals("its size not told", ContentRange(0, -1), ContentRange.of("bytes 0-99/*"))
        assertNull(ContentRange.of(null))
        assertNull("a refusal", ContentRange.of("bytes */1234"))
        assertNull(ContentRange.of("nonsense"))
    }
}
