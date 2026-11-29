package com.example.downloads

import java.util.concurrent.atomic.AtomicInteger

/**
 * Cooperative token-bucket rate limiter shared across active download connections.
 */
class SpeedLimiter(initialKbps: Int = 0) {
    private val limitBytesPerSec = AtomicInteger(initialKbps.coerceAtLeast(0) * 1024)
    private var windowStartNs = System.nanoTime()
    private var bytesInWindow = 0L
    private val lock = Any()

    fun setLimitKbps(kbps: Int) {
        limitBytesPerSec.set(kbps.coerceAtLeast(0) * 1024)
    }

    fun acquire(byteCount: Int) {
        val cap = limitBytesPerSec.get()
        if (cap <= 0 || byteCount <= 0) return

        var sleepMs = 0L
        synchronized(lock) {
            val now = System.nanoTime()
            val elapsedNs = now - windowStartNs
            if (elapsedNs >= 1_000_000_000L) {
                windowStartNs = now
                bytesInWindow = 0L
            }
            bytesInWindow += byteCount
            if (bytesInWindow > cap) {
                val remainingNs = 1_000_000_000L - elapsedNs
                if (remainingNs > 0L) {
                    sleepMs = (remainingNs / 1_000_000L).coerceIn(1L, 1000L)
                }
            }
        }
        if (sleepMs > 0L) {
            runCatching { Thread.sleep(sleepMs) }
        }
    }
}
