package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Settings
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.Collections

/**
 * A video's download held by a rule (Wi-Fi only here, its queue's hours the same way): it waits
 * and goes on with what it had; a broadcast being recorded ends there as its file, as Pause ends
 * it, and doesn't start again. Only a network gone for a moment lets a recording go on.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class HeldVideoTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val db = Db.inMemory(context)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val wifi = NetState(connected = true, local = true, unmetered = true, id = 1)
    private val mobile = NetState(connected = true, cellular = true, id = 2)
    private val net = MutableStateFlow(wifi)

    @Before
    fun up() {
        WorkManagerTestInitHelper.initializeTestWorkManager(context)
    }

    @After
    fun down() {
        scope.cancel()
        db.close()
    }

    /** Fetches ten bytes a run, then runs until it is stopped; a broadcast ends with its file when asked. */
    private class Videos(private val live: Boolean) : OwnTransfers {
        override val looks = true
        val began: MutableList<Long> = Collections.synchronizedList(mutableListOf())
        private val ended = CompletableDeferred<Unit>()

        override suspend fun run(item: DownloadEntity, kit: TransferKit): Transfer.Outcome {
            began += item.done
            val got = item.copy(done = item.done + 10)
            kit.persist(got)
            if (!live) awaitCancellation()
            ended.await()
            return Transfer.Outcome.Done(got.copy(size = got.done))
        }

        override fun finish(id: Long): Boolean {
            if (!live) return false
            ended.complete(Unit)
            return true
        }

        override fun forget(item: DownloadEntity) = Unit
    }

    private fun downloads(v: Videos) = Downloads(
        context, db.downloads(), db.taken(), Storage(context), MutableStateFlow(Settings(wifiOnly = true)), net,
        MutableStateFlow(false), Notices(context), { error("no computer here") }, keepAlive = {}, scope = scope, own = { v },
    )

    private suspend fun add(): Long = db.downloads().insert(
        DownloadEntity(url = "https://example.org/watch?v=a", fileName = "A broadcast.ts", dir = tmp.newFolder().path, state = DownloadState.QUEUED, media = "{}", page = "https://example.org/watch?v=a"),
    )

    private suspend fun row(id: Long, what: (DownloadEntity) -> Boolean): DownloadEntity = withTimeout(20_000) {
        var d = db.downloads().get(id)!!
        while (!what(d)) {
            delay(20)
            d = db.downloads().get(id)!!
        }
        d
    }

    private suspend fun started(v: Videos, times: Int, id: Long) = withTimeout(20_000) {
        while (v.began.size < times || db.downloads().get(id)!!.done < 10L * times) delay(20)
    }

    @Test
    fun a_video_held_by_its_rule_waits_and_goes_on_with_what_it_had() = runBlocking {
        val v = Videos(live = false)
        val id = add()
        downloads(v).poke()
        started(v, 1, id)
        net.value = mobile
        assertEquals(Hold.WIFI.code, row(id) { it.state == DownloadState.WAITING }.error)
        net.value = wifi
        started(v, 2, id)
        assertEquals("the second run began with the first one's ten bytes", listOf(0L, 10L), v.began.toList())
    }

    @Test
    fun a_recording_held_by_its_rule_ends_as_its_file_and_stays_so() = runBlocking {
        val v = Videos(live = true)
        val id = add()
        downloads(v).poke()
        started(v, 1, id)
        net.value = mobile
        assertEquals(10L, row(id) { it.state == DownloadState.DONE }.done)
        net.value = wifi
        delay(500)
        assertEquals("not started again", 1, v.began.size)
        assertEquals(DownloadState.DONE, db.downloads().get(id)!!.state)
    }

    @Test
    fun a_recording_whose_network_went_a_moment_records_on() = runBlocking {
        val v = Videos(live = true)
        val id = add()
        downloads(v).poke()
        started(v, 1, id)
        net.value = NetState()
        assertEquals(Hold.NETWORK.code, row(id) { it.state == DownloadState.WAITING }.error)
        net.value = wifi
        started(v, 2, id)
        assertEquals(listOf(0L, 10L), v.began.toList())
    }
}
