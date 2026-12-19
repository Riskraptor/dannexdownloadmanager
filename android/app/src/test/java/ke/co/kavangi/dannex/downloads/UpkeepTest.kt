package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.Upkeep.Wake
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Keeping the app running for its transfers: the service's start and end, and what wakes it again. */
class UpkeepTest {
    @Test
    fun the_service_starts_behind_other_apps_only_where_android_lets_it() {
        fun may(sdk: Int, onScreen: Boolean = false, exempt: Boolean = false, spent: Boolean = false) = Upkeep.mayStart(sdk, onScreen, exempt, spent)
        assertTrue("before Android 12, always", may(30))
        assertFalse(may(31))
        assertFalse(may(35))
        assertTrue("on the screen", may(35, onScreen = true))
        assertTrue("allowed to run in the background", may(35, exempt = true))
        // Android 15: six hours a day, until the app is opened again.
        assertFalse(may(35, exempt = true, spent = true))
        assertTrue(may(35, onScreen = true, spent = true))
    }

    @Test
    fun a_network_that_goes_for_a_while_doesnt_end_the_service() {
        for (h in listOf(Hold.NETWORK, Hold.WIFI, Hold.ROAMING, Hold.COMPUTER, Hold.SIGN_IN)) {
            assertEquals("$h", Upkeep.LINGER, Upkeep.patience(true, setOf(h)))
        }
        // Hours may pass before these: the app is woken for them.
        for (h in listOf(Hold.SCHEDULE, Hold.STOPPED, Hold.CHARGER, Hold.SPACE, Hold.FOLDER)) {
            assertEquals("$h", Upkeep.IDLE, Upkeep.patience(true, setOf(h)))
        }
        assertEquals("nothing waits", Upkeep.IDLE, Upkeep.patience(true, emptySet()))
        assertEquals("nothing to keep when it isn't in front", Upkeep.IDLE, Upkeep.patience(false, setOf(Hold.NETWORK)))
    }

    @Test
    fun each_wait_wakes_the_app_by_itself() {
        val s = Settings(wifiOnly = false)
        assertEquals(setOf(Wake.NETWORK), Upkeep.wakes(setOf(Hold.NETWORK), s))
        assertEquals("only Wi-Fi is allowed", setOf(Wake.WIFI), Upkeep.wakes(setOf(Hold.NETWORK), s.copy(wifiOnly = true)))
        // One waits for Wi-Fi and one for the charger: the first doesn't need the second's.
        assertEquals(setOf(Wake.WIFI, Wake.CHARGER), Upkeep.wakes(setOf(Hold.WIFI, Hold.CHARGER), s))
        assertEquals(setOf(Wake.ROOM), Upkeep.wakes(setOf(Hold.SPACE, Hold.SCHEDULE, Hold.FOLDER), s))
        assertEquals(emptySet<Wake>(), Upkeep.wakes(emptySet(), s))
        for (h in Hold.entries - Hold.SCHEDULE - Hold.STOPPED - Hold.FOLDER) assertEquals("$h", 1, Upkeep.wakes(setOf(h), s).size)
    }
}
