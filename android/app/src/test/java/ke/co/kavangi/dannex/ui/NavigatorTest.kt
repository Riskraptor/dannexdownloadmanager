package ke.co.kavangi.dannex.ui

import android.app.Application
import androidx.compose.runtime.mutableStateListOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The back stack the predictive back gesture looks under. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class NavigatorTest {
    private fun nav() = Navigator(mutableStateListOf(Navigator.HOME))

    @Test
    fun below_is_what_back_shows() {
        val n = nav()
        assertNull("nothing under the tabs", n.below)
        n.open("settings")
        assertEquals(Navigator.HOME, n.below)
        n.open("settings:data")
        assertEquals("settings", n.below)
        n.open("settings:data")
        assertEquals("the same route on top is not stacked twice", 3, n.depth)
        assertTrue(n.back())
        assertEquals("settings", n.current)
        assertEquals(Navigator.HOME, n.below)
    }

    @Test
    fun back_stops_at_the_tabs() {
        val n = nav()
        n.replaceAll("about")
        n.open("licenses")
        n.home()
        assertEquals(Navigator.HOME, n.current)
        assertFalse(n.back())
        assertNull(n.below)
    }
}
