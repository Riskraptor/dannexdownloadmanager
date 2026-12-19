package ke.co.kavangi.dannex.core

import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowNetworkCapabilities

/** What the phone's network is to downloads, and what happens to connections when it changes. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [23, 34], application = android.app.Application::class)
class NetworkMovesTest {
    private fun caps(transport: Int, vararg has: Int): NetworkCapabilities = ShadowNetworkCapabilities.newInstance().also { c ->
        shadowOf(c).addTransportType(transport)
        has.forEach { shadowOf(c).addCapability(it) }
    }

    private val wifi = caps(
        NetworkCapabilities.TRANSPORT_WIFI, NetworkCapabilities.NET_CAPABILITY_INTERNET,
        NetworkCapabilities.NET_CAPABILITY_NOT_METERED, NetworkCapabilities.NET_CAPABILITY_VALIDATED,
    )

    @Test
    fun a_network_is_read_with_its_number_and_what_is_behind_it() {
        val s = NetworkMonitor.read(wifi, id = 7)
        assertTrue(s.connected && s.local && s.unmetered && s.validated && !s.portal)
        assertEquals(7L, s.id)
        val cafe = NetworkMonitor.read(
            caps(NetworkCapabilities.TRANSPORT_WIFI, NetworkCapabilities.NET_CAPABILITY_INTERNET, NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL),
        )
        assertTrue(cafe.connected && cafe.portal && !cafe.validated)
    }

    @Test
    fun kept_off_the_network_is_no_network() {
        val s = NetworkMonitor.read(wifi, id = 7, blocked = true)
        assertFalse(s.connected)
        assertTrue(s.blocked)
        assertNull(s.route)
    }

    @Test
    fun the_route_changes_with_the_network_and_only_with_it() {
        val on = NetworkMonitor.read(wifi, id = 7)
        assertEquals(on.route, on.copy(validated = false, roaming = true).route)
        assertNotEquals(on.route, on.copy(id = 8).route)
        // A VPN keeps its own number while what carries it changes.
        assertNotEquals(on.route, on.copy(local = false, cellular = true).route)
    }

    @Test
    fun connections_are_let_go_when_the_phone_moves_to_another_network() {
        val scope = CoroutineScope(Dispatchers.Unconfined + Job())
        val net = MutableStateFlow(NetState(connected = true, local = true, unmetered = true, id = 1))
        var told = 0
        val moves = NetworkMoves(net, scope) { told++ }
        val old = moves.sockets.createSocket()
        net.value = net.value.copy(validated = false)
        assertFalse("the same network: nothing is let go", old.isClosed)
        net.value = NetState()
        assertEquals("no network is not a move", 0, moves.count)
        net.value = NetState(connected = true, cellular = true, id = 2)
        assertTrue("Wi-Fi's connection let go", old.isClosed)
        assertEquals(1, moves.count)
        assertEquals(1, told)
        val mobile = moves.sockets.createSocket()
        net.value = NetState(connected = true, local = true, unmetered = true, id = 3)
        assertTrue("mobile data isn't spent on once Wi-Fi is back", mobile.isClosed)
        assertEquals(2, moves.count)
        scope.cancel()
    }

    @Test
    fun the_phones_own_network_is_read_at_the_start() {
        val context = ApplicationProvider.getApplicationContext<android.content.Context>()
        val cm = context.getSystemService(ConnectivityManager::class.java)
        shadowOf(cm).setNetworkCapabilities(cm.activeNetwork, wifi)
        assertTrue(NetworkMonitor(context).state.value.connected)
    }
}
