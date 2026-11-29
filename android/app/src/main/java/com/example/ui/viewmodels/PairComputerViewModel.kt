package com.example.ui.viewmodels

import android.os.Build
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.example.AppContainer
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.remote.PairingLink
import com.example.remote.RemoteResult
import com.example.remote.TrustFactory
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

sealed interface PairingStepState {
    data object Idle : PairingStepState
    data object Connecting : PairingStepState
    data class AwaitingFingerprintConfirmation(
        val link: PairingLink,
        val phoneName: String,
        val caDerBytes: ByteArray,
        val formattedFingerprint: String
    ) : PairingStepState
    data class PairedSuccess(val computerName: String) : PairingStepState
    data class Error(val errorType: PairingErrorType) : PairingStepState
}

sealed interface PairingErrorType {
    data object InvalidInput : PairingErrorType
    data object CaMismatch : PairingErrorType
    data class WrongCode(val attemptsLeft: Int) : PairingErrorType
    data object NoCode : PairingErrorType
    data object TooSoon : PairingErrorType
    data class Network(val detail: String) : PairingErrorType
}

class PairComputerViewModel(
    private val remoteClient: DesktopRemoteClient,
    private val desktopRepository: DesktopRepository
) : ViewModel() {

    private val _state = MutableStateFlow<PairingStepState>(PairingStepState.Idle)
    val state: StateFlow<PairingStepState> = _state.asStateFlow()

    val defaultPhoneName: String = Build.MODEL?.takeIf { it.isNotBlank() } ?: "Android Phone"

    fun resetState() {
        _state.value = PairingStepState.Idle
    }

    fun submitPairingLink(rawLink: String, phoneName: String = defaultPhoneName) {
        val parsed = PairingLink.parse(rawLink)
        if (parsed == null) {
            _state.value = PairingStepState.Error(PairingErrorType.InvalidInput)
            return
        }
        startPairing(parsed, phoneName.ifBlank { defaultPhoneName })
    }

    fun submitManual(hostAndPort: String, code: String, phoneName: String) {
        val parsed = PairingLink.fromManualInput(hostAndPort, code)
        if (parsed == null) {
            _state.value = PairingStepState.Error(PairingErrorType.InvalidInput)
            return
        }
        startPairing(parsed, phoneName.ifBlank { defaultPhoneName })
    }

    private fun startPairing(link: PairingLink, phoneName: String) {
        if (_state.value is PairingStepState.Connecting) return
        _state.value = PairingStepState.Connecting

        viewModelScope.launch {
            when (val caResult = remoteClient.fetchCaCertificate(link.baseUrl)) {
                is RemoteResult.Success -> {
                    val fetched = caResult.data
                    val expectedSha = link.caSha256
                    if (expectedSha != null) {
                        if (!TrustFactory.constantTimeEquals(fetched.sha256Hex, expectedSha)) {
                            _state.value = PairingStepState.Error(PairingErrorType.CaMismatch)
                            return@launch
                        }
                        completePairing(link, phoneName, fetched.derBytes, fetched.sha256Hex)
                    } else {
                        // Legacy QR without &ca= or manual entry: ask user to verify SHA-256 fingerprint
                        _state.value = PairingStepState.AwaitingFingerprintConfirmation(
                            link = link,
                            phoneName = phoneName,
                            caDerBytes = fetched.derBytes,
                            formattedFingerprint = PairingLink.formatFingerprint(fetched.sha256Hex)
                        )
                    }
                }
                is RemoteResult.NetworkError -> {
                    _state.value = PairingStepState.Error(PairingErrorType.Network(caResult.message))
                }
                is RemoteResult.HttpError -> {
                    _state.value = PairingStepState.Error(PairingErrorType.Network(caResult.message))
                }
                else -> {
                    _state.value = PairingStepState.Error(PairingErrorType.Network("CA fetch failed"))
                }
            }
        }
    }

    fun confirmFingerprintAndPair() {
        val pending = _state.value as? PairingStepState.AwaitingFingerprintConfirmation ?: return
        _state.value = PairingStepState.Connecting
        viewModelScope.launch {
            val sha = TrustFactory.sha256Hex(pending.caDerBytes)
            completePairing(pending.link, pending.phoneName, pending.caDerBytes, sha)
        }
    }

    private suspend fun completePairing(
        link: PairingLink,
        phoneName: String,
        caDerBytes: ByteArray,
        caSha256: String
    ) {
        when (val pairRes = remoteClient.pair(link.baseUrl, caDerBytes, link.code, phoneName)) {
            is RemoteResult.Success -> {
                val saved = desktopRepository.savePairedComputer(
                    pairResponse = pairRes.data,
                    host = link.host,
                    port = link.port,
                    caDerBytes = caDerBytes,
                    caSha256 = caSha256
                )
                desktopRepository.refreshNow()
                _state.value = PairingStepState.PairedSuccess(saved.name)
            }
            is RemoteResult.WrongCode -> {
                _state.value = PairingStepState.Error(PairingErrorType.WrongCode(pairRes.attemptsLeft))
            }
            RemoteResult.NoCode -> {
                _state.value = PairingStepState.Error(PairingErrorType.NoCode)
            }
            RemoteResult.TooSoon -> {
                _state.value = PairingStepState.Error(PairingErrorType.TooSoon)
            }
            is RemoteResult.NetworkError -> {
                _state.value = PairingStepState.Error(PairingErrorType.Network(pairRes.message))
            }
            is RemoteResult.HttpError -> {
                _state.value = PairingStepState.Error(PairingErrorType.Network(pairRes.message))
            }
            else -> {
                _state.value = PairingStepState.Error(PairingErrorType.Network("Pairing failed"))
            }
        }
    }

    class Factory(private val container: AppContainer) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T {
            return PairComputerViewModel(
                remoteClient = container.remoteClient,
                desktopRepository = container.desktopRepository
            ) as T
        }
    }
}
