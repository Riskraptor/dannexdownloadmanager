package ke.co.kavangi.dannex.remote

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import java.net.Inet4Address
import java.net.InetAddress
import java.util.concurrent.Executors
import kotlin.coroutines.resume

/**
 * Finds paired computers again when their address changed (a new address from the router, Wi-Fi
 * instead of a cable): DDM advertises its remote control on the local network as `_ddm._tcp`
 * (DNS-SD), its TXT record `ca` the SHA-256 of its certificate authority, which is what this
 * phone knows each computer by (android/HANDOFF.md). Older DDMs don't advertise: then the last
 * address is all there is, and the person scans again.
 */
class Discovery(context: Context, private val scope: CoroutineScope) {

    /** A DDM seen on the local network. */
    /** A DDM heard on the local network: its authority (`ca`), DDM id (`id`, what pairing calls `computer`), where, its name and NodeId. */
    data class Seen(val caSha256: String, val host: String, val port: Int, val name: String, val node: String? = null, val id: String? = null)

    private val nsd = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val _seen = MutableStateFlow<Map<String, Seen>>(emptyMap())

    /** The DDMs seen since discovery started, by their authority. */
    val seen: StateFlow<Map<String, Seen>> = _seen.asStateFlow()

    private val _looking = MutableStateFlow(false)
    val looking: StateFlow<Boolean> = _looking.asStateFlow()

    private var listener: NsdManager.DiscoveryListener? = null
    private val toResolve = Channel<NsdServiceInfo>(Channel.UNLIMITED)
    private val executor = Executors.newSingleThreadExecutor()

    init {
        // One at a time: older Androids refuse a second resolve while one runs.
        scope.launch(Dispatchers.IO) {
            for (info in toResolve) {
                val resolved = withTimeoutOrNull(5_000) { resolve(info) } ?: continue
                take(resolved)
            }
        }
    }

    @Synchronized
    fun start() {
        val manager = nsd ?: return
        if (listener != null) return
        val l = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(serviceType: String) {
                _looking.value = true
            }

            override fun onServiceFound(info: NsdServiceInfo) {
                toResolve.trySend(info)
            }

            override fun onServiceLost(info: NsdServiceInfo) = Unit
            override fun onDiscoveryStopped(serviceType: String) {
                _looking.value = false
            }

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                _looking.value = false
                synchronized(this@Discovery) { listener = null }
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = Unit
        }
        listener = l
        runCatching { manager.discoverServices(TYPE, NsdManager.PROTOCOL_DNS_SD, l) }
            .onFailure {
                listener = null
                _looking.value = false
            }
    }

    @Synchronized
    fun stop() {
        val l = listener ?: return
        listener = null
        runCatching { nsd?.stopServiceDiscovery(l) }
        _looking.value = false
    }

    private suspend fun resolve(info: NsdServiceInfo): NsdServiceInfo? {
        val manager = nsd ?: return null
        return suspendCancellableCoroutine { cont ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                val cb = object : NsdManager.ServiceInfoCallback {
                    override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) {
                        if (cont.isActive) cont.resume(null)
                    }

                    override fun onServiceUpdated(updated: NsdServiceInfo) {
                        runCatching { manager.unregisterServiceInfoCallback(this) }
                        if (cont.isActive) cont.resume(updated)
                    }

                    override fun onServiceLost() = Unit
                    override fun onServiceInfoCallbackUnregistered() = Unit
                }
                runCatching { manager.registerServiceInfoCallback(info, executor, cb) }
                    .onFailure { if (cont.isActive) cont.resume(null) }
                cont.invokeOnCancellation { runCatching { manager.unregisterServiceInfoCallback(cb) } }
            } else {
                @Suppress("DEPRECATION")
                runCatching {
                    manager.resolveService(
                        info,
                        object : NsdManager.ResolveListener {
                            override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                                if (cont.isActive) cont.resume(null)
                            }

                            override fun onServiceResolved(info: NsdServiceInfo) {
                                if (cont.isActive) cont.resume(info)
                            }
                        },
                    )
                }.onFailure { if (cont.isActive) cont.resume(null) }
            }
        }
    }

    private fun take(info: NsdServiceInfo) {
        val ca = info.attributes["ca"]?.toString(Charsets.UTF_8)?.trim()?.lowercase()
            ?.takeIf { Regex("^[0-9a-f]{64}$").matches(it) } ?: return
        val addresses: List<InetAddress> = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            info.hostAddresses
        } else {
            @Suppress("DEPRECATION")
            listOfNotNull(info.host)
        }
        // IPv4 first: the address DDM's certificate names on every home network.
        val address = (addresses.firstOrNull { it is Inet4Address } ?: addresses.firstOrNull())
            ?.hostAddress?.substringBefore('%') ?: return
        if (info.port !in 1..65535) return
        fun txt(k: String) = info.attributes[k]?.toString(Charsets.UTF_8)?.trim()?.takeIf { it.isNotEmpty() }
        val node = txt("node")?.lowercase()?.takeIf { Regex("^[0-9a-f]{64}$").matches(it) }
        _seen.update { it + (ca to Seen(ca, address, info.port, txt("name") ?: info.serviceName.orEmpty(), node, txt("id"))) }
    }

    companion object {
        const val TYPE = "_ddm._tcp."
    }
}
