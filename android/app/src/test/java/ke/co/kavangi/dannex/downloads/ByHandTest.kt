package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.queues.Queues
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What a person does to downloads in the list: off it and back, another queue, another name, another address. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ByHandTest {
    @get:Rule val tmp = TemporaryFolder()
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val db = Db.inMemory(context)
    private val dao = db.downloads()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val queues = Queues(db.queues(), dao)

    @Before
    fun up() {
        WorkManagerTestInitHelper.initializeTestWorkManager(context)
        runBlocking { queues.prepare(Settings()) }
    }

    @After
    fun down() {
        scope.cancel()
        db.close()
    }

    /** The app's downloads, held so that only what is asked happens. */
    private val downloads = Downloads(
        context, dao, db.taken(), Storage(context), MutableStateFlow(Settings()), MutableStateFlow(NetState()),
        MutableStateFlow(false), Notices(context), { error("no computer here") }, keepAlive = {}, scope = scope,
        beforeStart = { awaitCancellation() }, queues = queues,
    )

    private suspend fun add(name: String, state: DownloadState = DownloadState.QUEUED, done: Long = 0, queue: Long? = null) =
        dao.insert(DownloadEntity(url = "https://example.org/$name", fileName = name, dir = tmp.root.path, state = state, size = 100, done = done, queueId = queue, resumable = true))

    private suspend fun shown() = withTimeout(5_000) { dao.observe().first() }.map { it.id }.toSet()

    @Test
    fun off_the_list_at_once_and_back_as_it_was() = runBlocking {
        val a = add("a.iso", DownloadState.PAUSED, done = 40)
        val b = add("b.iso", DownloadState.DONE)
        val part = File(tmp.root, "a.iso.ddm.part").apply { writeText("forty") }
        val job = downloads.removeSoon(listOf(a, b), deleteFile = false)
        withTimeout(5_000) { dao.observe().first { it.isEmpty() } }
        assertNull("another can be added in its place meanwhile", dao.unfinished("https://example.org/a.iso"))
        assertTrue("nothing is thrown away yet", part.exists())
        downloads.bringBack(listOf(a, b)).join()
        assertEquals(setOf(a, b), shown())
        assertEquals(40L, dao.get(a)!!.done)
        assertEquals(DownloadState.PAUSED, dao.get(a)!!.state)
        job.cancel()
    }

    @Test
    fun one_that_ran_comes_back_in_its_turn() = runBlocking {
        val a = add("a.iso", DownloadState.RUNNING)
        dao.takeOff(listOf(a), 5, false)
        assertEquals(listOf(a), dao.takenOff(5).map { it.id })
        assertEquals(emptyList<Long>(), dao.takenOff(4).map { it.id })
        assertEquals(1, dao.putBack(listOf(a)))
        assertEquals(DownloadState.QUEUED, dao.get(a)!!.state)
        assertEquals("nothing left to bring back", 0, dao.putBack(listOf(a)))
    }

    @Test
    fun what_the_person_changes_while_it_runs_stays() = runBlocking {
        val a = add("a.iso", DownloadState.RUNNING)
        val asStarted = dao.get(a)!!
        dao.place(a, 1, 7)
        dao.saveRun(asStarted.copy(done = 60))
        assertEquals(60L, dao.get(a)!!.done)
        assertEquals("its new queue", 1L, dao.get(a)!!.queueId)
        assertEquals(7, dao.get(a)!!.queueOrder)
        // Removed meanwhile: a last save doesn't bring it back.
        dao.delete(a)
        dao.saveRun(asStarted.copy(done = 80))
        assertNull(dao.get(a))
    }

    @Test
    fun into_a_queue_after_those_there_and_out_again() = runBlocking {
        val (a, b, c) = listOf("a", "b", "c").map { add(it) }
        downloads.setQueue(listOf(a), 1).join()
        downloads.setQueue(listOf(c, b), 1).join()
        assertEquals(listOf(a, c, b), dao.inQueue(1).map { it.id })
        downloads.reorder(1, listOf(b, a, c)).join()
        assertEquals(listOf(b, a, c), dao.inQueue(1).map { it.id })
        downloads.setQueue(listOf(a), Queues.NONE).join()
        assertNull(dao.get(a)!!.queueId)
        assertEquals(listOf(b, c), dao.inQueue(1).map { it.id })
    }

    @Test
    fun another_name_takes_the_part_along_and_never_another_file_s() = runBlocking {
        val a = add("a.iso", DownloadState.PAUSED, done = 5)
        File(tmp.root, "a.iso.ddm.part").writeText("12345")
        File(tmp.root, "there.iso").writeText("another file")
        assertEquals(NotRenamed.TAKEN, downloads.rename(a, "There"))
        assertEquals("a.iso", dao.get(a)!!.fileName)
        assertNull(downloads.rename(a, "Holiday disc"))
        assertEquals("Holiday disc.iso", dao.get(a)!!.fileName)
        assertEquals("12345", File(tmp.root, "Holiday disc.iso.ddm.part").readText())
        assertFalse(File(tmp.root, "a.iso.ddm.part").exists())
        assertTrue("kept whatever the server calls it", dao.get(a)!!.ownName)
        assertEquals("another file", File(tmp.root, "there.iso").readText())
    }

    @Test
    fun a_fresh_address_keeps_what_is_there() = runBlocking {
        val a = add("a.iso", DownloadState.ERROR, done = 55)
        dao.upsert(dao.get(a)!!.copy(finalUrl = "https://old.example.org/x", validator = "\"v1\"", error = Problem.GONE.code, retries = 5))
        downloads.renewAddress(a, " https://example.org/fresh ").join()
        val d = dao.get(a)!!
        assertEquals("https://example.org/fresh", d.url)
        assertNull(d.finalUrl)
        assertNull("what is there is matched by its size", d.validator)
        assertEquals(55L, d.done)
        assertEquals(DownloadState.QUEUED, d.state)
        assertEquals(0, d.retries)
    }

    @Test
    fun a_new_download_goes_to_the_queue_asked_for() = runBlocking {
        suspend fun queueOf(queueId: Long?, name: String) = (downloads.add("https://example.org/$name", queueId = queueId) as Added.New).let { dao.get(it.id)!!.queueId }
        assertEquals("the main one unless told otherwise", 1L, queueOf(null, "one.zip"))
        assertNull(queueOf(Queues.NONE, "two.zip"))
        assertEquals("one that isn't there any more", 1L, queueOf(99, "three.zip"))
        assertNotNull(dao.unfinished("https://example.org/one.zip"))
    }

    @Test
    fun a_private_tabs_file_forgets_where_it_came_from_once_done() = runBlocking {
        suspend fun saved(privately: Boolean, file: String): DownloadEntity {
            val added = downloads.add(
                "https://films.example/$file", title = "Party plans", referer = "https://films.example/party", cookies = "session=1",
                startNow = false, folderUri = null, name = file, privately = privately,
            ) as Added.New
            return dao.get(added.id)!!
        }
        val kept = saved(true, "a.pdf")
        assertEquals("needed until it is here", "session=1", kept.cookies)
        val done = kept.copy(finalUrl = "https://cdn.films.example/a.pdf?key=1", page = "https://films.example/party").forgotten()
        assertEquals(listOf(null, null, null, null, null), listOf(done.cookies, done.referer, done.title, done.page, done.finalUrl))
        assertEquals("a.pdf", done.fileName)
        val open = saved(false, "b.pdf")
        assertEquals(open, open.forgotten())
    }
}
