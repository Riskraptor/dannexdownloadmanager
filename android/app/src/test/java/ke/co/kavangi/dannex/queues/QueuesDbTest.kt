package ke.co.kavangi.dannex.queues

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueRun
import ke.co.kavangi.dannex.data.QueueTally
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.Hold
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Calendar
import java.util.TimeZone

/** The queues in the database: the allowed hours of before taken over, what adding, removing and ending one does. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class QueuesDbTest {
    private val db = Db.inMemory(ApplicationProvider.getApplicationContext<Context>())
    private val dao = db.downloads()

    /** Wednesday 9 December 2026, noon. */
    private var time = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
        clear()
        set(2026, Calendar.DECEMBER, 9, 12, 0)
    }
    private val mirrored = mutableListOf<QueueEntity>()
    private val queues = Queues(db.queues(), dao, mirror = { mirrored += it }, clock = { time.clone() as Calendar })

    @After
    fun down() = db.close()

    private suspend fun add(name: String, state: DownloadState = DownloadState.QUEUED, queue: Long? = null, order: Int = 0, computer: String? = null, size: Long = 100, finished: Long? = null) =
        dao.insert(DownloadEntity(url = "https://example.org/$name", fileName = name, dir = "/x", state = state, queueId = queue, queueOrder = order, computerId = computer, size = size, finishedAt = finished))

    private suspend fun queueOf(id: Long) = dao.get(id)!!.queueId

    @Test
    fun the_allowed_hours_of_before_become_the_main_queue_s_and_what_waited_for_them_still_does() = runBlocking {
        val waiting = add("a", DownloadState.WAITING)
        val paused = add("b", DownloadState.PAUSED)
        val failed = add("c", DownloadState.ERROR)
        val done = add("d", DownloadState.DONE)
        val sent = add("e", computer = "pc")
        queues.prepare(Settings(scheduleOn = true, scheduleStart = 23 * 60, scheduleEnd = 6 * 60, scheduleDays = Days.WEEKDAYS))
        val main = queues.main
        assertEquals(Timetable(23 * 60, 6 * 60, Days.WEEKDAYS), main.timetable)
        assertEquals(listOf(1L, 1L, 1L), listOf(waiting, paused, failed).map { queueOf(it) })
        assertNull("finished ones wait for nothing", queueOf(done))
        assertNull("a computer's file never waited for the hours", queueOf(sent))
        assertEquals(Hold.SCHEDULE, queues.termsAt(time)(dao.get(waiting)!!)!!.hold)
    }

    @Test
    fun without_hours_before_the_main_queue_has_none_and_keeps_the_ones_there_were() = runBlocking {
        queues.prepare(Settings(scheduleOn = false, scheduleStart = 120, scheduleEnd = 300))
        assertNull(queues.main.timetable)
        assertEquals(Standing.Open(), queues.standing(queues.main))
        // Turned on again later, it has the hours the person had set.
        assertEquals(Timetable(120, 300, Days.ALL), queues.main.copy(timed = true).timetable)
    }

    @Test
    fun the_second_start_changes_nothing() = runBlocking {
        queues.prepare(Settings(scheduleOn = true))
        queues.change(QueueEntity.MAIN) { it.copy(startMinute = 5 * 60, name = "Everything") }
        val later = add("later")
        val again = Queues(db.queues(), dao)
        again.prepare(Settings(scheduleOn = false))
        assertEquals(5 * 60, again.main.startMinute)
        assertTrue(again.main.timed)
        assertEquals("Everything", again.main.name)
        assertNull("in no queue by choice", queueOf(later))
    }

    @Test
    fun the_main_queue_s_hours_are_kept_in_settings_too() = runBlocking {
        queues.prepare(Settings())
        queues.change(QueueEntity.MAIN) { it.copy(timed = true, startMinute = 90) }
        assertEquals(90, mirrored.last().startMinute)
        val other = queues.add(QueueEntity(name = "Night"))
        val before = mirrored.size
        queues.change(other) { it.copy(startMinute = 10) }
        assertEquals("only the main one's", before, mirrored.size)
        // A settings file read: its hours are the main queue's.
        queues.adopt(Settings(scheduleOn = true, scheduleStart = 600, scheduleEnd = 700))
        assertEquals(Timetable(600, 700, Days.ALL), queues.main.timetable)
    }

    @Test
    fun a_queue_removed_gives_its_downloads_to_the_main_one_and_undo_puts_both_back() = runBlocking {
        queues.prepare(Settings())
        val night = queues.add(QueueEntity(name = "Night", timed = true))
        val first = add("main", queue = 1, order = 4)
        val b = add("b", queue = night, order = 2)
        val a = add("a", queue = night, order = 1)
        val q = queues.of(night)!!
        queues.remove(night)
        assertNull(queues.of(night))
        assertEquals("in their order, after those there", listOf(first, a, b), dao.inQueue(1).map { it.id })
        queues.putBack(q, listOf(a, b))
        assertEquals(q, queues.of(night))
        assertEquals(listOf(a, b), dao.inQueue(night).map { it.id })
        // The main one stays whoever asks.
        queues.remove(QueueEntity.MAIN)
        assertNotNull(queues.of(QueueEntity.MAIN))
    }

    @Test
    fun the_order_is_the_person_s_and_the_main_one_stays_first() = runBlocking {
        queues.prepare(Settings())
        val a = queues.add(QueueEntity(name = "a"))
        val b = queues.add(QueueEntity(name = "b"))
        val c = queues.add(QueueEntity(name = "c"))
        queues.reorder(listOf(c, 1, a, b))
        assertEquals(listOf(1L, c, a, b), queues.list.value.map { it.id })
        assertEquals("kept", listOf(1L, c, a, b), Queues(db.queues(), dao).apply { prepare(Settings()) }.list.value.map { it.id })
    }

    @Test
    fun the_end_of_a_run_is_told_once_with_what_it_brought() = runBlocking {
        queues.prepare(Settings())
        val night = queues.add(QueueEntity(name = "Night", timed = true, stops = true))
        queues.start(night)
        assertEquals(QueueRun.STARTED, queues.of(night)!!.run)
        val began = time.timeInMillis
        add("before", DownloadState.DONE, night, finished = began - 1)
        add("one", DownloadState.DONE, night, size = 700, finished = began + 10)
        val last = add("two", queue = night, size = 300)
        add("lost", DownloadState.ERROR, night)
        add("rest", DownloadState.PAUSED, night)
        queues.began(night)
        assertNull("one still waits", queues.ended(night))
        dao.upsert(dao.get(last)!!.copy(state = DownloadState.DONE, finishedAt = began + 20))
        time.add(Calendar.HOUR, 1)
        val e = queues.ended(night)!!
        assertEquals(QueueTally(2, 1_000), e.done)
        assertEquals(1, e.failed)
        assertNull("told once", queues.ended(night))
        // Started by hand: it is over, and the clock counts again.
        assertEquals(QueueRun.TIMETABLE, queues.of(night)!!.run)
    }

    @Test
    fun a_download_added_to_an_empty_night_waits_for_the_next_one() = runBlocking {
        queues.prepare(Settings())
        val night = queues.add(QueueEntity(name = "Night", timed = true, startMinute = 60))
        assertEquals("nothing done yet today", Standing.Open(), queues.standing(queues.of(night)!!))
        queues.addingToEmpty(night)
        val tomorrow = (time.clone() as Calendar).apply {
            set(Calendar.HOUR_OF_DAY, 1)
            add(Calendar.DAY_OF_MONTH, 1)
        }
        assertEquals(Standing.Closed(tomorrow.timeInMillis), queues.standing(queues.of(night)!!))
        // Started by hand it takes what is added to it at once.
        queues.start(night)
        queues.addingToEmpty(night)
        assertEquals(Standing.Open(early = true), queues.standing(queues.of(night)!!))
    }

    @Test
    fun what_is_next_counts_only_what_waits_for_a_queue() = runBlocking {
        queues.prepare(Settings())
        val night = queues.add(QueueEntity(name = "Night", timed = true, stops = true, startMinute = 60))
        fun d(error: String?, queue: Long?) = DownloadEntity(url = "u", fileName = "f", dir = "/", state = DownloadState.WAITING, error = error, queueId = queue)
        assertNull(queues.nextUp(listOf(d(Hold.WIFI.code, night), d(null, night), d(Hold.SCHEDULE.code, null))))
        val next = queues.nextUp(listOf(d(Hold.SCHEDULE.code, night), d(Hold.SCHEDULE.code, night)))!!
        assertEquals(2, next.files)
        assertEquals(13 * 3_600_000L, next.at - time.timeInMillis)
    }
}
