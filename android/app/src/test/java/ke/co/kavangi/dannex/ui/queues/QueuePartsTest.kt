package ke.co.kavangi.dannex.ui.queues

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.ui.oneui.moved
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Calendar
import java.util.Locale

/** What the queues' cards are drawn from. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class)
class QueuePartsTest {
    @Test
    fun a_night_is_two_stretches_of_the_day() {
        assertEquals(listOf(0.25f to 0.5f), dayParts(6 * 60, 12 * 60))
        assertEquals(listOf(0f to 0.25f, 0.75f to 1f), dayParts(18 * 60, 6 * 60))
        assertEquals("until its list is done", listOf(0.5f to 1f), dayParts(12 * 60, null))
        assertEquals("the same hour: all day", listOf(0f to 1f), dayParts(60, 60))
    }

    @Test
    @Config(sdk = [24, 35])
    fun the_week_s_letters_begin_with_monday() {
        assertEquals(listOf("M", "T", "W", "T", "F", "S", "S"), dayLetters(Locale.ENGLISH).map { it.take(1) })
        assertEquals(listOf("M", "D", "M", "D", "F", "S", "S"), dayLetters(Locale.GERMAN).map { it.take(1) })
        for (l in listOf("ar", "he", "ja", "ru", "sw", "pt", "pl")) {
            val letters = dayLetters(Locale.forLanguageTag(l))
            assertEquals(7, letters.size)
            assertTrue("$l: $letters", letters.all { it.length in 1..4 })
        }
    }

    @Test
    fun a_queue_s_view_has_what_is_left_in_it_in_its_order() {
        val main = QueueEntity.main()
        val night = QueueEntity(id = 2, name = "Night", timed = true, stops = true)
        fun d(id: Long, queue: Long?, order: Int, state: DownloadState = DownloadState.QUEUED, size: Long = 100, done: Long = 0) =
            DownloadEntity(id = id, url = "u$id", fileName = "f$id", dir = "/", queueId = queue, queueOrder = order, state = state, size = size, done = done, addedAt = id)
        val now = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 12)
            set(Calendar.MINUTE, 30)
        }
        val (m, n) = viewsOf(
            listOf(main, night),
            listOf(d(1, 2, 2), d(2, 2, 1, done = 40), d(3, 2, 3, DownloadState.DONE), d(4, null, 0), d(5, 2, 4, size = -1)),
            now,
        )
        assertEquals(emptyList<DownloadEntity>(), m.items)
        assertTrue(m.open)
        assertEquals(listOf(2L, 1L, 5L), n.items.map { it.id })
        assertEquals(160, n.left)
        assertTrue(n.standing is Standing.Closed)
        assertEquals(12 * 60 + 30, n.nowMinute)
    }

    @Test
    fun a_dragged_row_takes_the_place_and_the_others_make_room() {
        val l = listOf(1, 2, 3, 4)
        assertEquals(listOf(2, 3, 1, 4), moved(l, 1, 3))
        assertEquals(listOf(4, 1, 2, 3), moved(l, 4, 1))
        assertEquals(l, moved(l, 2, 2))
        assertEquals("a row that went meanwhile", l, moved(l, 2, 9))
    }
}
