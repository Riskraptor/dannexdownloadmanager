package com.example.remote

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import com.example.data.PairedComputerDao
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.util.concurrent.Executors

/**
 * Discovers DDM desktop instances on the local network via mDNS/DNS-SD (`_ddm._tcp.`).
 * Matches advertised TXT records (`ca=<sha256>` or `id=<computerId>`) against paired computers
 * so DHCP or Wi-Fi/Ethernet IP changes heal automatically.
 */
class NsdDiscoveryManager(
    context: Context,
    private val pairedComputerDao: PairedComputerDao,
    private val scope: CoroutineScope
) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val _isLooking = MutableStateFlow(false)
    val isLooking: StateFlow<Boolean> = _isLooking.asStateFlow()

    private var activeListener: NsdManager.DiscoveryListener? = null
    private val resolveExecutor = Executors.newSingleThreadExecutor()

    fun startDiscovery() {
        val manager = nsdManager ?: return
        if (activeListener != null) return

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(serviceType: String) {
                _isLooking.value = true
            }

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                if (serviceInfo.serviceType.contains(SERVICE_TYPE_PREFIX)) {
                    resolveService(manager, serviceInfo)
                }
            }

            override fun onServiceLost(serviceInfo: NsdServiceInfo) = Unit

            override fun onDiscoveryStopped(serviceType: String) {
                _isLooking.value = false
                activeListener = null
            }

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                _isLooking.value = false
                activeListener = null
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {
                _isLooking.value = false
                activeListener = null
            }
        }

        activeListener = listener
        runCatching {
            manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure {
            activeListener = null
            _isLooking.value = false
        }
    }

    fun stopDiscovery() {
        val manager = nsdManager ?: return
        val listener = activeListener ?: return
        runCatching { manager.stopServiceDiscovery(listener) }
        activeListener = null
        _isLooking.value = false
    }

    private fun resolveService(manager: NsdManager, serviceInfo: NsdServiceInfo) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            runCatching {
                manager.registerServiceInfoCallback(
                    serviceInfo,
                    resolveExecutor,
                    object : NsdManager.ServiceInfoCallback {
                        override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) = Unit
                        override fun onServiceUpdated(updated: NsdServiceInfo) {
                            handleResolved(updated)
                            runCatching { manager.unregisterServiceInfoCallback(this) }
                        }
                        override fun onServiceLost() = Unit
                        override fun onServiceInfoCallbackUnregistered() = Unit
                    }
                )
            }
        } else {
            @Suppress("DEPRECATION")
            runCatching {
                manager.resolveService(serviceInfo, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) = Unit
                    override fun onServiceResolved(resolved: NsdServiceInfo) {
                        handleResolved(resolved)
                    }
                })
            }
        }
    }

    private fun handleResolved(info: NsdServiceInfo) {
        val hostAddress = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            info.hostAddresses.firstOrNull()?.hostAddress
        } else {
            @Suppress("DEPRECATION")
            info.host?.hostAddress
        } ?: return
        val port = info.port
        if (port !in 1..65535) return

        val caAttr = info.attributes["ca"]?.toString(Charsets.UTF_8)?.lowercase()
        val idAttr = info.attributes["id"]?.toString(Charsets.UTF_8)

        scope.launch(Dispatchers.IO) {
            val paired = pairedComputerDao.getAll()
            val match = paired.firstOrNull { comp ->
                (caAttr != null && comp.caSha256.equals(caAttr, ignoreCase = true)) ||
                    (idAttr != null && comp.id == idAttr)
            }
            if (match != null && (match.host != hostAddress || match.port != port)) {
                pairedComputerDao.updateEndpoint(
                    id = match.id,
                    host = hostAddress,
                    port = port,
                    seenAtMs = System.currentTimeMillis()
                )
            }
        }
    }

    companion object {
        const val SERVICE_TYPE = "_ddm._tcp."
        private const val SERVICE_TYPE_PREFIX = "_ddm._tcp"
    }
}
