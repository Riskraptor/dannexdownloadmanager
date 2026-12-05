package ke.co.kavangi.dannex.downloads

import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.TakenEntity
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The phone's database behind "each send saved once": a file from the computer's outbox is found
 * when the same send comes in its Send to → Phone list (one id in both), which the lookup by the
 * list's own column alone missed: that is how a file came twice.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ReceivedOnceDbTest {
    private val db = Db.inMemory(ApplicationProvider.getApplicationContext())

    @After
    fun down() = db.close()

    @Test
    fun a_file_from_the_outbox_is_found_by_its_id_from_either_list() = runBlocking {
        val dao = db.downloads()
        dao.insert(DownloadEntity(url = "https://pc/api/outbox/ab12", fileName = "clip.mp4", dir = "/x", computerId = "ca", outboxId = "ab12"))
        // The older lookup, by the Send to → Phone list's column: it doesn't see the outbox's file.
        assertNull(dao.findSent("ca", "ab12"))
        assertNotNull(dao.findFrom("ca", "ab12"))
        dao.insert(DownloadEntity(url = "https://pc/get/cd34/k/a.zip", fileName = "a.zip", dir = "/x", computerId = "ca", sentId = "cd34"))
        assertNotNull(dao.findFrom("ca", "cd34"))
        assertNull("another computer's", dao.findFrom("other", "cd34"))
    }

    @Test
    fun what_was_taken_is_kept_once_per_computer_and_item() = runBlocking {
        val taken = db.taken()
        taken.add(TakenEntity("ca", "l1", 1))
        taken.add(TakenEntity("ca", "l1", 2)) // heard again: the first kept
        taken.add(TakenEntity("other", "l1", 3))
        assertEquals(listOf(TakenEntity("ca", "l1", 1)), taken.of("ca"))
        taken.forget("ca", "l1")
        assertEquals(emptyList<TakenEntity>(), taken.of("ca"))
        assertEquals(1, taken.of("other").size)
    }
}
