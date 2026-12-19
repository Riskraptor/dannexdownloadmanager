package ke.co.kavangi.dannex.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.PowerManager
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The network the phone is on now, as downloads and the computers' cards need to know it. */
data class NetState(
    val connected: Boolean = false,
    /** Wi-Fi or a cable: the local network a computer can be on. */
    val local: Boolean = false,
    /** Not paid by the amount (Wi-Fi, usually): what "Wi-Fi only" waits for. */
    val unmetered: Boolean = false,
    val cellular: Boolean = false,
    val vpn: Boolean = false,
    /** On mobile data abroad (another operator's network). */
    val roaming: Boolean = false,
    /** Which network it is: another number, another network (0: none, or not known). */
    val id: Long = 0,
    /** Android found the internet behind it. */
    val validated: Boolean = true,
    /** A Wi-Fi that wants signing in first (a café's, a hotel's): it answers every address with its own page. */
    val portal: Boolean = false,
    /** Android keeps this app off it for now (Data Saver, deep sleep): the same as no network. */
    val blocked: Boolean = false,
) {
    /** The way bytes go now, null without a network: when it changes, the connections made over the old one are let go. */
    val route: String? get() = if (connected) "$id $local $cellular" else null
}

/** Follows the phone's default network, and Battery Saver. */
class NetworkMonitor(context: Context) {

    private val cm = context.getSystemService(ConnectivityManager::class.java)
    private val power = context.getSystemService(PowerManager::class.java)
    private val _state = MutableStateFlow(now())
    val state: StateFlow<NetState> = _state.asStateFlow()

    private val _saver = MutableStateFlow(power?.isPowerSaveMode == true)

    /** Battery Saver on: downloads take one connection each. */
    val batterySaver: StateFlow<Boolean> = _saver.asStateFlow()

    private val _charging = MutableStateFlow(chargingNow(context))

    /** On the charger: what big files wait for when Settings asks so. */
    val charging: StateFlow<Boolean> = _charging.asStateFlow()

    init {
        runCatching {
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.N) {
                cm?.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                    private var blocked = false

                    override fun onAvailable(network: Network) {
                        blocked = false
                    }

                    override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                        _state.value = read(caps, idOf(network), blocked)
                    }

                    // Android 10 and later say when this app alone is kept off the network.
                    override fun onBlockedStatusChanged(network: Network, isBlocked: Boolean) {
                        blocked = isBlocked
                        _state.value = read(cm.getNetworkCapabilities(network), idOf(network), blocked)
                    }

                    override fun onLost(network: Network) {
                        _state.value = NetState()
                    }
                })
            } else {
                // Android 6 has no default-network callback: any change of any network, then
                // the active one read again.
                cm?.registerNetworkCallback(
                    android.net.NetworkRequest.Builder().build(),
                    object : ConnectivityManager.NetworkCallback() {
                        override fun onAvailable(network: Network) {
                            refresh()
                        }

                        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                            refresh()
                        }

                        override fun onLost(network: Network) {
                            refresh()
                        }
                    },
                )
            }
        }
        runCatching {
            val filter = android.content.IntentFilter().apply {
                addAction(android.content.Intent.ACTION_POWER_CONNECTED)
                addAction(android.content.Intent.ACTION_POWER_DISCONNECTED)
            }
            androidx.core.content.ContextCompat.registerReceiver(
                context,
                object : android.content.BroadcastReceiver() {
                    override fun onReceive(c: Context, i: android.content.Intent) {
                        _charging.value = i.action == android.content.Intent.ACTION_POWER_CONNECTED
                    }
                },
                filter,
                androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
        runCatching {
            val filter = android.content.IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)
            androidx.core.content.ContextCompat.registerReceiver(
                context,
                object : android.content.BroadcastReceiver() {
                    override fun onReceive(c: Context, i: android.content.Intent) {
                        _saver.value = power?.isPowerSaveMode == true
                    }
                },
                filter,
                androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
    }

    /** The network of the moment (none while Android keeps this app off it). */
    private fun now(): NetState = cm?.activeNetwork?.let { read(cm.getNetworkCapabilities(it), idOf(it)) } ?: NetState()

    /** Read again now (a worker woken by the system before the callback ran). */
    fun refresh(): NetState = now().also { _state.value = it }

    companion object {
        /** Whether the phone is on a charger now (the battery's last word, kept by Android). */
        fun chargingNow(context: Context): Boolean = runCatching {
            val i = context.registerReceiver(null, android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED))
            val plugged = i?.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, 0) ?: 0
            plugged != 0
        }.getOrDefault(false)

        private fun idOf(n: Network): Long = runCatching { n.networkHandle }.getOrDefault(n.hashCode().toLong())

        fun read(caps: NetworkCapabilities?, id: Long = 0, blocked: Boolean = false): NetState {
            if (caps == null || blocked) return NetState(blocked = blocked)
            if ( !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                !caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
                !caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
            ) {
                return NetState()
            }
            val wifi = caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
            val cable = caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
            return NetState(
                connected = true,
                local = wifi || cable,
                unmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) || cable,
                cellular = caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),
                vpn = caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN),
                roaming = caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) &&
                    android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P &&
                    !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_ROAMING),
                id = id,
                validated = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),
                portal = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL),
            )
        }
    }
}
