package ke.co.kavangi.dannex.core

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicInteger

/**
 * The phone going from one network to another (Wi-Fi to mobile data, back, or to another Wi-Fi):
 * every connection made with [sockets] is let go at once, so what was downloading asks for its
 * next bytes over the new network within a second or two instead of waiting on a silent one,
 * and stops spending mobile data once Wi-Fi is there.
 */
class NetworkMoves(net: StateFlow<NetState>, scope: CoroutineScope, private val onMoved: () -> Unit = {}) {
    val sockets = MovableSockets()
    private val moves = AtomicInteger()

    /** How many times so far: a connection that ended while this grew didn't fail. */
    val count: Int get() = moves.get()

    init {
        scope.launch {
            var last = net.value.route
            net.map { it.route }.distinctUntilChanged().collect { route ->
                // No network: the queue stops what runs; what is left goes when there is one again.
                if (route == null) return@collect
                if (last != null && route != last) {
                    moves.incrementAndGet()
                    sockets.closeAll()
                    onMoved()
                }
                last = route
            }
        }
    }
}
