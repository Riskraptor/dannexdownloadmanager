package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.TimeUnit

/** What a download's row says as the queue lets it wait, run and wait again. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class QueueTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val db = Db.inMemory(context)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val server = MockWebServer()
    private val net = MutableStateFlow(NetState())

    @Before
    fun up() {
        WorkManagerTestInitHelper.initializeTestWorkManager(context)
        // A slow file: the download is still running when its row is looked at.
        server.enqueue(
            MockResponse.Builder().code(200).body(Buffer().write(ByteArray(SIZE))).throttleBody(1024, 1, TimeUnit.SECONDS).build(),
        )
        server.start()
    }

    @After
    fun down() {
        scope.cancel()
        server.close()
        db.close()
    }

    private suspend fun row(id: Long, what: (DownloadEntity) -> Boolean): DownloadEntity = withTimeout(20_000) {
        var d = db.downloads().get(id)!!
        while (!what(d)) {
            delay(20)
            d = db.downloads().get(id)!!
        }
        d
    }

    @Test
    fun a_running_download_no_longer_says_what_it_waited_for() = runBlocking {
        val id = db.downloads().insert(
            DownloadEntity(url = server.url("/a.bin").toString(), fileName = "a.bin", dir = tmp.newFolder().path, state = DownloadState.QUEUED),
        )
        val d = Downloads(
            context, db.downloads(), db.taken(), Storage(context), MutableStateFlow(Settings(wifiOnly = false)), net,
            MutableStateFlow(false), Notices(context), { error("no computer here") }, keepAlive = {}, scope = scope,
        )
        d.poke()
        assertEquals(Hold.NETWORK.code, row(id) { it.state == DownloadState.WAITING }.error)
        net.value = NetState(connected = true, id = 1)
        // Its size is known once its first answer was saved to the row.
        assertNull(row(id) { it.state == DownloadState.RUNNING && it.size == SIZE.toLong() }.error)
    }

    private companion object {
        const val SIZE = 64 * 1024
    }
}
