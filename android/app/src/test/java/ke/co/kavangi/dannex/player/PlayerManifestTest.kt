package ke.co.kavangi.dannex.player

import android.app.Application
import android.content.ComponentName
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.MainActivity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The merged manifest: the player starts turning with the phone, in a task of its own. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class PlayerManifestTest {
    private val context: Application = ApplicationProvider.getApplicationContext()

    private fun info(c: Class<*>) = context.packageManager.getActivityInfo(ComponentName(context, c), PackageManager.GET_META_DATA)

    @Test
    fun thePlayerStartsFollowingThePhone() {
        val player = info(PlayerActivity::class.java)
        assertEquals(Turning.requested(Turn.FOLLOW), player.screenOrientation)
        // It turns without being made again (no flash, nothing reloaded).
        assertTrue(player.configChanges and ActivityInfo.CONFIG_ORIENTATION != 0)
        assertTrue(player.configChanges and ActivityInfo.CONFIG_SCREEN_SIZE != 0)
    }

    @Test
    fun theAppsOwnScreensNeverTakeThePlayersTurn() {
        val player = info(PlayerActivity::class.java)
        val main = info(MainActivity::class.java)
        // Its own task: leaving it returns to screens that keep their own orientation.
        assertNotEquals(main.taskAffinity, player.taskAffinity)
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED, main.screenOrientation)
    }
}
