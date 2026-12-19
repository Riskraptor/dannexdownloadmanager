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
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Pause all and Resume all from a notification or a restart start the app for it: they act on
 * the list as the phone keeps it, not on a screen's list that nobody has read yet.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class WholeListTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val db = Db.inMemory(context)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @Before
    fun up() = WorkManagerTestInitHelper.initializeTestWorkManager(context)

    @After
    fun down() {
        scope.cancel()
        db.close()
    }

    /** The downloads of an app just started, its queue held so that only what is asked happens. */
    private fun downloads() = Downloads(
        context, db.downloads(), db.taken(), Storage(context), MutableStateFlow(Settings()), MutableStateFlow(NetState()),
        MutableStateFlow(false), Notices(context), { error("no computer here") }, keepAlive = {}, scope = scope,
        beforeStart = { awaitCancellation() },
    )

    private suspend fun add(state: DownloadState) =
        db.downloads().insert(DownloadEntity(url = "https://example.org/$state", fileName = "$state.bin", dir = "/x", state = state))

    private suspend fun states() = db.downloads().let { dao -> ids.map { dao.get(it)!!.state } }
    private val ids = mutableListOf<Long>()

    @Test
    fun an_app_just_started_pauses_and_resumes_everything() = runBlocking {
        for (s in listOf(DownloadState.QUEUED, DownloadState.WAITING, DownloadState.ERROR, DownloadState.DONE)) ids += add(s)
        val d = downloads()
        d.pauseAll().join()
        assertEquals(listOf(DownloadState.PAUSED, DownloadState.PAUSED, DownloadState.ERROR, DownloadState.DONE), states())
        d.resumeAll().join()
        assertEquals(listOf(DownloadState.QUEUED, DownloadState.QUEUED, DownloadState.QUEUED, DownloadState.DONE), states())
    }
}
