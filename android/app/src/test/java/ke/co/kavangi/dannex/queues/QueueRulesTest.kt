package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueNetwork
import ke.co.kavangi.dannex.data.QueueRun
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.Conditions
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Rules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Calendar
import java.util.TimeZone

/** Where a queue stands, what its Start now and Stop do and until when, and who gets a place. */
class QueueRulesTest {
    /** December 2026: Monday the 7th … Sunday the 13th. */
    private fun at(day: Int, hour: Int, minute: Int = 0): Calendar = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
        clear()
        set(2026, Calendar.DECEMBER, day, hour, minute)
    }

    private val night = QueueEntity(id = 2, name = "Night", timed = true, startMinute = 60, stops = true, stopMinute = 7 * 60)
    private val always = QueueEntity(id = 3, name = "Big files")

    @Test
    fun by_the_clock_it_opens_and_closes() {
        assertEquals(Standing.Closed(at(10, 1).timeInMillis), QueueRules.standing(night, at(9, 12)))
        assertEquals(Standing.Open(until = at(9, 7).timeInMillis), QueueRules.standing(night, at(9, 3)))
        assertEquals(Standing.Open(), QueueRules.standing(always, at(9, 12)))
    }

    @Test
    fun start_now_holds_until_the_next_start_by_the_clock() {
        val q = QueueRules.started(night, at(9, 12))
        assertEquals(QueueRun.STARTED, q.run)
        assertEquals(Standing.Open(early = true), QueueRules.standing(q, at(9, 12)))
        assertEquals("still, at ten in the evening", Standing.Open(early = true), QueueRules.standing(q, at(9, 22)))
        // From its own hour on it is an ordinary night: it stops at seven.
        assertEquals(Standing.Open(until = at(10, 7).timeInMillis), QueueRules.standing(q, at(10, 2)))
        assertEquals(Standing.Closed(at(11, 1).timeInMillis), QueueRules.standing(q, at(10, 8)))
    }

    @Test
    fun stop_holds_until_the_next_start_by_the_clock() {
        val q = QueueRules.stopped(night, at(9, 3))
        assertEquals(Standing.Stopped(at(10, 1).timeInMillis), QueueRules.standing(q, at(9, 3)))
        assertEquals(Standing.Open(until = at(10, 7).timeInMillis), QueueRules.standing(q, at(10, 1)))
        // Without hours: only Start now lets it go on.
        val s = QueueRules.stopped(always, at(9, 3))
        assertEquals(Standing.Stopped(null), QueueRules.standing(s, at(20, 3)))
        assertEquals(Standing.Open(), QueueRules.standing(QueueRules.started(s, at(20, 3)), at(20, 3)))
    }

    @Test
    fun start_now_within_its_hours_only_takes_back_a_stop() {
        val q = QueueRules.started(QueueRules.stopped(night, at(9, 3)), at(9, 4))
        assertEquals(QueueRun.TIMETABLE, q.run)
        assertEquals("it still ends by the clock", Standing.Open(until = at(9, 7).timeInMillis), QueueRules.standing(q, at(9, 4)))
    }

    @Test
    fun one_without_a_stop_rests_once_its_list_is_done() {
        val q = night.copy(stops = false)
        assertEquals(Standing.Open(), QueueRules.standing(q, at(9, 14)))
        val done = QueueRules.ranOut(q.copy(beganAt = at(9, 1).timeInMillis), at(9, 4).timeInMillis)
        assertNull(done.beganAt)
        assertEquals(Standing.Closed(at(10, 1).timeInMillis), QueueRules.standing(done, at(9, 14)))
        assertEquals("the next night it runs again", Standing.Open(), QueueRules.standing(done, at(10, 1)))
    }

    @Test
    fun hours_just_chosen_count_from_their_next_start() {
        fun edit(q: QueueEntity, now: Calendar, f: (QueueEntity) -> QueueEntity) = QueueRules.standing(QueueRules.edited(q, f(q), now), now)
        val tomorrow = Standing.Closed(at(10, 1).timeInMillis)
        assertEquals("its stop taken away in the afternoon: last night is over", tomorrow, edit(night, at(9, 16)) { it.copy(stops = false) })
        assertEquals("its stop taken away while it runs", Standing.Open(), edit(night, at(9, 3)) { it.copy(stops = false) })
        assertEquals("hours given to one without", tomorrow, edit(always, at(9, 16)) { it.copy(timed = true) })
        assertEquals("another start, already past today", Standing.Closed(at(10, 14).timeInMillis), edit(night.copy(stops = false), at(9, 16)) { it.copy(startMinute = 14 * 60) })
        assertEquals("with a stop they are open if the day says so", Standing.Open(until = at(9, 18).timeInMillis), edit(night, at(9, 16)) { it.copy(startMinute = 14 * 60, stopMinute = 18 * 60) })
        val named = night.copy(stops = false).let { QueueRules.edited(it, it.copy(name = "Late"), at(9, 16)) }
        assertEquals("another name changes nothing else", 0L, named.doneAt)
    }

    @Test
    fun a_run_started_by_hand_is_over_with_its_list() {
        val q = QueueRules.ranOut(QueueRules.started(night, at(9, 12)), at(9, 13).timeInMillis)
        assertEquals(Standing.Closed(at(10, 1).timeInMillis), QueueRules.standing(q, at(9, 13)))
        // A Stop stays one.
        assertEquals(QueueRun.STOPPED, QueueRules.ranOut(QueueRules.stopped(always, at(9, 12)), at(9, 13).timeInMillis).run)
    }

    @Test
    fun the_next_look_is_at_the_hour_that_changes_something() {
        assertEquals(at(10, 1).timeInMillis, QueueRules.nextChange(night, at(9, 12)))
        assertEquals(at(9, 7).timeInMillis, QueueRules.nextChange(night, at(9, 3)))
        assertEquals("started early: its own hour, from when it has an end", at(10, 1).timeInMillis, QueueRules.nextChange(QueueRules.started(night, at(9, 12)), at(9, 12)))
        assertNull(QueueRules.nextChange(always, at(9, 12)))
        assertNull(QueueRules.nextChange(night.copy(stops = false), at(9, 12)))
    }

    @Test
    fun a_clock_set_back_frees_what_was_remembered_for_later() {
        // Tapped Stop with the clock a year ahead by mistake; then it was put right.
        val ahead = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply { timeInMillis = at(9, 3).timeInMillis + 365L * 86_400_000 }
        val q = QueueRules.stopped(night, ahead).copy(doneAt = ahead.timeInMillis, beganAt = ahead.timeInMillis)
        val now = at(9, 3)
        val right = QueueRules.sane(q, now.timeInMillis)
        assertEquals(now.timeInMillis, right.runAt)
        assertEquals(now.timeInMillis, right.doneAt)
        assertEquals(now.timeInMillis, right.beganAt)
        assertEquals("the Stop ends at the next start", Standing.Open(until = at(10, 7).timeInMillis), QueueRules.standing(right, at(10, 2)))
        assertSame("nothing to put right", right, QueueRules.sane(right, now.timeInMillis))
    }

    @Test
    fun no_day_chosen_means_every_day() {
        assertEquals(Days.ALL, night.copy(days = 0).timetable!!.days)
    }

    @Test
    fun a_queue_has_rules_of_its_own_beside_settings() {
        val wifi = NetState(connected = true, local = true, unmetered = true)
        val mobile = NetState(connected = true, cellular = true)
        val item = DownloadEntity(url = "https://example.org/a.iso", fileName = "a.iso", dir = "/x", size = 10, queueId = 2)
        fun hold(q: QueueEntity, net: NetState, s: Settings = Settings(), charging: Boolean = false, hour: Int = 3) =
            Rules.hold(item, s, Conditions(net, charging, queue = { QueueRules.terms(q, at(9, hour)) }))
        assertEquals(Hold.SCHEDULE, hold(night, wifi, hour = 12))
        assertEquals(Hold.STOPPED, hold(QueueRules.stopped(night, at(9, 2)), wifi))
        assertNull(hold(night, wifi))
        assertEquals("the hour is said before the network", Hold.SCHEDULE, hold(night, NetState(), hour = 12))
        // Any network, whatever Settings says; Wi-Fi only, whatever Settings says.
        assertNull(hold(night.copy(network = QueueNetwork.ANY), mobile, Settings(wifiOnly = true)))
        assertEquals(Hold.WIFI, hold(night.copy(network = QueueNetwork.WIFI), mobile, Settings(wifiOnly = false)))
        assertEquals(Hold.WIFI, hold(night, mobile, Settings(wifiOnly = true)))
        assertEquals(Hold.CHARGER, hold(night.copy(charging = true), wifi))
        assertNull(hold(night.copy(charging = true), wifi, charging = true))
        // A computer's file is in no queue, whatever its row says.
        assertNull(Rules.hold(item.copy(computerId = "pc"), Settings(), Conditions(wifi, false, queue = { QueueRules.terms(night, at(9, 12)) }, computerReachable = { true })))
    }

    @Test
    fun its_own_number_of_tries() {
        val s = Settings(retryCount = 5)
        assertEquals(5, QueueRules.settingsFor(null, s).retryCount)
        assertEquals(5, QueueRules.settingsFor(night, s).retryCount)
        assertEquals(0, QueueRules.settingsFor(night.copy(tries = 0), s).retryCount)
        assertEquals(20, QueueRules.settingsFor(night.copy(tries = 20), s).retryCount)
    }

    @Test
    fun places_go_to_those_in_no_queue_then_queue_by_queue() {
        fun d(id: Long, queue: Long?, order: Int = 0) = DownloadEntity(id = id, url = "u", fileName = "f", dir = "/", queueId = queue, queueOrder = order)
        val items = listOf(d(1, 3, 2), d(2, 2, 2), d(3, null), d(4, 2, 1), d(5, 3, 1), d(6, 99))
        val order = QueueRules.inOrder(items, listOf(night, always)).map { it.id }
        // 6 is in a queue that isn't there any more: as one in none.
        assertEquals(listOf(3L, 6L, 4L, 2L, 5L, 1L), order)
    }

    @Test
    fun the_queue_that_starts_next_is_one_something_waits_in() {
        val later = night.copy(id = 4, name = "Evening", startMinute = 20 * 60)
        val queues = listOf(always, night, later)
        assertNull(QueueRules.nextUp(queues, emptyMap(), at(9, 12)))
        assertEquals(NextUp(later, at(9, 20).timeInMillis, 1), QueueRules.nextUp(queues, mapOf(2L to 3, 4L to 1, 3L to 9), at(9, 12)))
        assertEquals(NextUp(night, at(10, 1).timeInMillis, 3), QueueRules.nextUp(queues, mapOf(2L to 3), at(9, 12)))
        assertNull("it runs", QueueRules.nextUp(queues, mapOf(2L to 3), at(9, 3)))
    }

    @Test
    fun a_queue_with_its_own_number_doesnt_wait_for_the_others() {
        val own = always.copy(atOnce = 2)
        val s = Slots(shared = 3, queues = listOf(night, own))
        // Three of the shared places taken by one queue and by those in none.
        assertTrue(s.take(null) && s.take(2) && s.take(null))
        assertFalse(s.take(2))
        assertFalse(s.take(null))
        assertTrue(s.take(3) && s.take(3))
        assertFalse(s.take(3))
    }

    @Test
    fun a_phone_never_runs_more_than_a_dozen() {
        val queues = (2L..5L).map { QueueEntity(id = it, name = "q$it", atOnce = 6) }
        val s = Slots(shared = 5, queues = queues)
        s.occupy(null)
        val taken = queues.sumOf { q -> (1..6).count { s.take(q.id) } }
        assertEquals(Slots.MOST - 1, taken)
    }
}
