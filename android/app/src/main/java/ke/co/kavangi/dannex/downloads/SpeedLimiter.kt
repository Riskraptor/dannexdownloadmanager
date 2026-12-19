package ke.co.kavangi.dannex.downloads

import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The speed limit shared by every connection of every download: a token bucket refilled at the
 * limit's rate, at most one second's worth held, so a burst never exceeds it by much and the
 * average is the limit. Waiting suspends (no thread is held). A queue's limit lies within the
 * whole app's ([outer]): its bytes wait for both.
 */
class SpeedLimiter(private val outer: SpeedLimiter? = null, private val now: () -> Long = System::nanoTime) {
    @Volatile
    private var bytesPerSecond = 0L
    private var tokens = 0.0
    private var last = now()
    private val lock = Mutex()

    /** KB/s; 0: no limit. */
    fun setLimitKbps(kbps: Int) {
        bytesPerSecond = kbps.coerceAtLeast(0) * 1024L
    }

    val limited: Boolean get() = bytesPerSecond > 0 || outer?.limited == true

    /** Wait until [bytes] may be taken. */
    suspend fun take(bytes: Int) {
        own(bytes)
        outer?.take(bytes)
    }

    private suspend fun own(bytes: Int) {
        val rate = bytesPerSecond
        if (rate <= 0 || bytes <= 0) return
        val waitNanos = lock.withLock {
            val t = now()
            tokens = (tokens + (t - last) / 1e9 * rate).coerceAtMost(rate.toDouble())
            last = t
            tokens -= bytes
            if (tokens >= 0) 0L else (-tokens / rate * 1e9).toLong()
        }
        if (waitNanos > 0) delay((waitNanos / 1_000_000).coerceAtLeast(1))
    }
}
