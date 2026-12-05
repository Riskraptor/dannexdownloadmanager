package ke.co.kavangi.dannex.ui.pair

import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.remote.Authority
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.PairingLink
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Trust
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers

/** Where pairing stands. */
sealed interface PairStep {
    data object Scanning : PairStep

    /** Asking the computer for its authority ([stage] [REACHING]), checking it, then pairing ([PAIRING]). */
    data class Working(val host: String, val stage: Int = REACHING) : PairStep

    /** No pin in the code: the person compares the fingerprint with DDM's Options → Remote. */
    data class Confirm(val link: PairingLink, val authority: Authority, val fingerprint: String) : PairStep

    data class Done(val computerId: String, val name: String) : PairStep

    /** [stage]: the step it failed at (the computer not reached, not the one in the code, the pairing refused). */
    data class Failed(val failure: Failure, val left: Int? = null, val link: PairingLink? = null, val stage: Int = REACHING) : PairStep

    companion object {
        /** Pairing's steps, as its line on the screen shows them. */
        const val REACHING = 0
        const val CHECKING = 1
        const val PAIRING = 2
    }
}

/**
 * Pairing with a computer's DDM, as android/HANDOFF.md and the requirements describe it: the
 * authority fetched once over an unchecked connection, checked against the QR code's pin (or
 * the person's eyes), then trusted alone; the code sent over that trust; the token kept
 * encrypted.
 */
class PairViewModel(private val g: Graph, context: Context) : ViewModel() {
    private val _step = MutableStateFlow<PairStep>(PairStep.Scanning)
    val step: StateFlow<PairStep> = _step.asStateFlow()

    /** This phone's name as the computer will list it. */
    val phoneName = MutableStateFlow(defaultName(context))

    private var busy = false

    fun reset() {
        busy = false
        _step.value = PairStep.Scanning
    }

    /** A scanned, shared or typed link. */
    fun start(link: PairingLink) {
        if (busy) return
        busy = true
        _step.value = PairStep.Working(link.host)
        viewModelScope.launch {
            when (val a = g.client.fetchAuthority(link.host, link.port)) {
                is RemoteResult.Err -> fail(a.failure, link = link, stage = PairStep.REACHING)
                is RemoteResult.Ok -> {
                    val pin = link.caSha256
                    when {
                        pin == null -> {
                            busy = false
                            _step.value = PairStep.Confirm(
                                link, a.value,
                                a.value.serverFingerprint ?: PairingLink.fingerprint(a.value.sha256),
                            )
                        }
                        !Trust.sameDigest(pin, a.value.sha256) -> fail(Failure.CA_MISMATCH, link = link, stage = PairStep.CHECKING)
                        else -> pair(link, a.value)
                    }
                }
            }
        }
    }

    /** The person saw the same fingerprint in DDM: pair. */
    fun confirm() {
        val c = _step.value as? PairStep.Confirm ?: return
        busy = true
        viewModelScope.launch { pair(c.link, c.authority) }
    }

    private suspend fun pair(link: PairingLink, authority: Authority) {
        _step.value = PairStep.Working(link.host, PairStep.PAIRING)
        val name = phoneName.value.trim().ifEmpty { Build.MODEL }.take(60)
        // This phone's iroh NodeId goes with the pairing: DDM then lets it in from anywhere.
        val mine = withContext(Dispatchers.IO) { ke.co.kavangi.dannex.remote.Tunnel.ensureStarted(g.context) }
        when (val r = g.client.pair(link.host, link.port, authority, link.code, name, mine)) {
            is RemoteResult.Err -> fail(r.failure, r.left, link, PairStep.PAIRING)
            is RemoteResult.Ok -> {
                val c = g.computers.save(link.host, link.port, authority, r.value, link.node, sentNode = mine != null)
                busy = false
                _step.value = PairStep.Done(c.caSha256, c.name)
            }
        }
    }

    private fun fail(f: Failure, left: Int? = null, link: PairingLink? = null, stage: Int = PairStep.REACHING) {
        busy = false
        _step.value = PairStep.Failed(f, left, link, stage)
    }

    companion object {
        fun defaultName(context: Context): String =
            // The name the person gave the phone (Android 7.1 and later), else its make and model.
            (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N_MR1) runCatching { Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) }.getOrNull() else null)
                ?.takeIf { it.isNotBlank() }
                ?: listOf(Build.MANUFACTURER.replaceFirstChar { it.uppercase() }, Build.MODEL).joinToString(" ")
    }
}
