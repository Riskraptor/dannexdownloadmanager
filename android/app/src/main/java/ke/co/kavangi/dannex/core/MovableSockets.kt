package ke.co.kavangi.dannex.core

import java.net.InetAddress
import java.net.Socket
import java.util.Collections
import java.util.WeakHashMap
import javax.net.SocketFactory

/**
 * Plain sockets, remembered so that all of them can be let go at once when the phone moves to
 * another network. A connection made over the old one would otherwise stay on it: silent until
 * its time runs out when that network is gone (a minute), or still paid by the amount on mobile
 * data after Wi-Fi is back. Closed, whatever waits on them fails at once and asks again over
 * the network the phone is on now, and no pool hands them out again.
 */
class MovableSockets : SocketFactory() {
    private val open: MutableSet<Socket> = Collections.newSetFromMap(WeakHashMap())

    /** Let go of every connection made so far; how many there were. */
    fun closeAll(): Int {
        val all = synchronized(open) { open.toList().also { open.clear() } }
        all.forEach { runCatching { it.close() } }
        return all.count()
    }

    private fun kept(s: Socket): Socket {
        synchronized(open) {
            open.removeAll { it.isClosed }
            open += s
        }
        return s
    }

    override fun createSocket(): Socket = kept(Socket())

    override fun createSocket(host: String?, port: Int): Socket = kept(Socket(host, port))

    override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket =
        kept(Socket(host, port, localHost, localPort))

    override fun createSocket(host: InetAddress?, port: Int): Socket = kept(Socket(host, port))

    override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket =
        kept(Socket(address, port, localAddress, localPort))
}
