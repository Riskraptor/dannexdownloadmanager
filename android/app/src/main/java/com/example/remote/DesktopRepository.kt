package com.example.remote

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.Base64
import com.example.data.PairedComputerDao
import com.example.data.PairedComputerEntity
import com.example.downloads.DownloadPlanner
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

data class ComputerLiveState(
    val computer: PairedComputerEntity,
    val connectionState: ComputerConnectionState = ComputerConnectionState.LOOKING,
    val listAnswer: ListAnswer? = null,
    val failureCount: Int = 0,
    val lastUpdatedMs: Long = 0L
)

/**
 * Coordinates pairing, live polling (`1s` foreground / `10s` background / exponential backoff when
 * unreachable), NSD endpoint healing, and remote commands across all paired DDM computers.
 */
class DesktopRepository(
    private val context: Context,
    private val pairedComputerDao: PairedComputerDao,
    private val remoteClient: DesktopRemoteClient,
    private val tokenVault: TokenVault,
    private val nsdDiscovery: NsdDiscoveryManager,
    private val scope: CoroutineScope,
    private val onSentFilesDiscovered: (PairedComputerEntity, List<DesktopSentFileInfo>) -> Unit
) {
    val pairedComputers: StateFlow<List<PairedComputerEntity>> = pairedComputerDao.observeAll()
        .stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val _liveStates = MutableStateFlow<Map<String, ComputerLiveState>>(emptyMap())
    val liveStates: StateFlow<Map<String, ComputerLiveState>> = _liveStates.asStateFlow()

    private val _isForeground = MutableStateFlow(true)
    private var pollingJob: Job? = null

    init {
        scope.launch {
            pairedComputers.collect { list ->
                syncStateMapWithPairedList(list)
                if (list.isNotEmpty() && pollingJob == null) {
                    startPolling()
                } else if (list.isEmpty()) {
                    pollingJob?.cancel()
                    pollingJob = null
                    nsdDiscovery.stopDiscovery()
                }
            }
        }
    }

    fun setScreenVisible(visible: Boolean) {
        _isForeground.value = visible
        if (visible && pairedComputers.value.isNotEmpty()) {
            refreshNow()
        }
    }

    fun refreshNow() {
        scope.launch(Dispatchers.IO) {
            pairedComputers.value.forEach { pollSingle(it) }
        }
    }

    suspend fun savePairedComputer(
        pairResponse: PairResponse,
        host: String,
        port: Int,
        caDerBytes: ByteArray,
        caSha256: String
    ): PairedComputerEntity {
        val encrypted = tokenVault.encrypt(pairResponse.token)
        val now = System.currentTimeMillis()
        val entity = PairedComputerEntity(
            id = pairResponse.id,
            name = pairResponse.name,
            host = host,
            port = port,
            caCertBase64 = Base64.encodeToString(caDerBytes, Base64.NO_WRAP),
            caSha256 = caSha256.lowercase(),
            encryptedTokenBase64 = encrypted.ciphertextBase64,
            tokenIvBase64 = encrypted.ivBase64,
            lastSeenMs = now,
            createdAtMs = now
        )
        pairedComputerDao.upsert(entity)
        return entity
    }

    suspend fun renameComputer(computerId: String, newName: String) {
        val trimmed = newName.trim()
        if (trimmed.isNotEmpty()) {
            pairedComputerDao.rename(computerId, trimmed)
        }
    }

    suspend fun unpairComputer(computer: PairedComputerEntity) {
        // Best-effort notify desktop to revoke token; unpair locally even if offline.
        remoteClient.forget(computer)
        pairedComputerDao.deleteById(computer.id)
    }

    private fun startPolling() {
        pollingJob?.cancel()
        pollingJob = scope.launch(Dispatchers.IO) {
            while (isActive) {
                val list = pairedComputers.value
                if (list.isEmpty()) break

                var anyConnected = false
                var minFailureCount = Int.MAX_VALUE

                for (comp in list) {
                    val state = pollSingle(comp)
                    if (state.connectionState == ComputerConnectionState.CONNECTED) {
                        anyConnected = true
                    } else {
                        minFailureCount = minOf(minFailureCount, state.failureCount)
                    }
                }

                val delayMs = when {
                    anyConnected -> if (_isForeground.value) 1_000L else 10_000L
                    minFailureCount == Int.MAX_VALUE -> 2_000L
                    else -> DownloadPlanner.unreachableBackoffMillis(minFailureCount)
                }
                delay(delayMs)
            }
        }
    }

    private suspend fun pollSingle(computer: PairedComputerEntity): ComputerLiveState {
        val current = _liveStates.value[computer.id] ?: ComputerLiveState(computer)
        val isLoopback = computer.host == "127.0.0.1" ||
            computer.host.equals("localhost", ignoreCase = true) ||
            computer.host == "::1"
        if (!isLoopback && !isOnLocalWifiOrEthernet()) {
            val updated = current.copy(
                computer = computer,
                connectionState = ComputerConnectionState.UNREACHABLE_NO_WIFI
            )
            updateLiveState(computer.id, updated)
            return updated
        }

        val updated = when (val result = remoteClient.getList(computer)) {
            is RemoteResult.Success -> {
                nsdDiscovery.stopDiscovery()
                pairedComputerDao.updateEndpoint(
                    id = computer.id,
                    host = computer.host,
                    port = computer.port,
                    seenAtMs = System.currentTimeMillis()
                )
                if (result.data.sent.isNotEmpty()) {
                    onSentFilesDiscovered(computer, result.data.sent)
                }
                current.copy(
                    computer = computer,
                    connectionState = ComputerConnectionState.CONNECTED,
                    listAnswer = result.data,
                    failureCount = 0,
                    lastUpdatedMs = System.currentTimeMillis()
                )
            }
            RemoteResult.NotPaired -> {
                current.copy(
                    computer = computer,
                    connectionState = ComputerConnectionState.FORGOTTEN_NOT_PAIRED,
                    failureCount = 0
                )
            }
            RemoteResult.BusyNoAnswer -> {
                current.copy(
                    computer = computer,
                    connectionState = ComputerConnectionState.BUSY_NO_ANSWER,
                    failureCount = current.failureCount + 1
                )
            }
            else -> {
                val failures = current.failureCount + 1
                nsdDiscovery.startDiscovery()
                val connState = if (failures <= 2 && nsdDiscovery.isLooking.value) {
                    ComputerConnectionState.LOOKING
                } else {
                    ComputerConnectionState.UNREACHABLE_CLOSED_OR_OFF
                }
                current.copy(
                    computer = computer,
                    connectionState = connState,
                    failureCount = failures
                )
            }
        }
        updateLiveState(computer.id, updated)
        return updated
    }

    private fun syncStateMapWithPairedList(list: List<PairedComputerEntity>) {
        val current = _liveStates.value.toMutableMap()
        val ids = list.map { it.id }.toSet()
        current.keys.retainAll(ids)
        for (comp in list) {
            val prev = current[comp.id]
            current[comp.id] = prev?.copy(computer = comp) ?: ComputerLiveState(computer = comp)
        }
        _liveStates.value = current
    }

    private fun updateLiveState(id: String, state: ComputerLiveState) {
        val mutable = _liveStates.value.toMutableMap()
        mutable[id] = state
        _liveStates.value = mutable
    }

    private fun isOnLocalWifiOrEthernet(): Boolean {
        val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            ?: return true
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        // Allow Wi-Fi, Ethernet, or VPN over local network (plus emulator loopbacks in test).
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
    }
}
