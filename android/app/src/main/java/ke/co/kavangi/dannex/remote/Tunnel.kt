package ke.co.kavangi.dannex.remote

import android.content.Context
import java.io.File
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketAddress
import java.security.SecureRandom
import javax.net.SocketFactory

/**
 * Reaching a paired computer from anywhere (away from home, on mobile data): iroh, through
 * DDM's small native library (android/tunnel, Rust). Each computer gets a port on 127.0.0.1 whose
 * connections go to that computer's DDM over iroh (directly when a path can be punched, through a
 * relay otherwise, end to end encrypted, the computer proven by its id); the HTTPS inside is
 * unchanged, so the computer's authority is still the only one trusted, and the token still sent.
 */
object Tunnel {
    /** How a computer is reached through the tunnel. */
    enum class Way { NONE, DIRECT, RELAYED }

    /** Whether the native library is in this APK and loaded on this phone. */
    val available: Boolean by lazy { runCatching { System.loadLibrary("ddm_tunnel") }.isSuccess }

    @Volatile
    private var myId: String? = null

    @JvmStatic private external fun start(key: ByteArray): String?

    @JvmStatic private external fun forward(node: String, known: String?): Int

    @JvmStatic private external fun close(port: Int)

    @JvmStatic private external fun path(node: String): Int

    @JvmStatic private external fun lastError(): String?

    /** Why the tunnel's last connection failed (for the log), or null. */
    fun error(): String? = if (available && myId != null) runCatching { lastError() }.getOrNull() else null

    /** Start this phone's endpoint (its key kept in the app's own files); its id, or null. */
    @Synchronized
    fun ensureStarted(context: Context): String? {
        myId?.let { return it }
        if (!available) return null
        val file = File(context.noBackupFilesDir, "iroh.key")
        val key = file.takeIf { it.length() == 32L }?.readBytes() ?: ByteArray(32).also {
            SecureRandom().nextBytes(it)
            file.writeBytes(it)
        }
        return runCatching { start(key) }.getOrNull()?.also { myId = it }
    }

    /**
     * The local port reaching computer [node] at the addresses it last said ([ReachAnswer.known]:
     * its relay and direct addresses, dialled as given; null: looked up by its id); asked again
     * with newer ones, the same port dials those from then on. 0 when it can't be opened.
     */
    fun portFor(context: Context, node: String, known: String? = null): Int {
        if (ensureStarted(context) == null) return 0
        return runCatching { forward(node, known) }.getOrDefault(0)
    }

    fun way(node: String): Way = if (!available || myId == null) Way.NONE else when (runCatching { path(node) }.getOrDefault(0)) {
        1 -> Way.DIRECT
        2 -> Way.RELAYED
        else -> Way.NONE
    }

    fun stop(port: Int) {
        if (available && myId != null) runCatching { close(port) }
    }
}

/**
 * Sockets to 127.0.0.1:[port] whatever address they are asked for: the URL keeps the
 * computer's own address (its certificate names it, and DDM checks the Host it is asked by),
 * while the bytes go through the tunnel's port.
 */
class TunnelSocketFactory(private val port: Int) : SocketFactory() {
    // 127.0.0.1, where the tunnel listens (Android's loopback address of choice is ::1).
    private fun local() = InetSocketAddress(InetAddress.getByAddress("localhost", byteArrayOf(127, 0, 0, 1)), port)

    override fun createSocket(): Socket = object : Socket() {
        override fun connect(endpoint: SocketAddress?, timeout: Int) = super.connect(local(), timeout)
        override fun connect(endpoint: SocketAddress?) = super.connect(local())
    }

    override fun createSocket(host: String?, port: Int): Socket = createSocket().apply { connect(local()) }
    override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket = createSocket(host, port)
    override fun createSocket(host: InetAddress?, port: Int): Socket = createSocket().apply { connect(local()) }
    override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket =
        createSocket(address, port)
}
