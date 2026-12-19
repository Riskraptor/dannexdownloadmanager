package ke.co.kavangi.dannex.downloads

/**
 * One download's speed over its last minute: [SIZE] values, one at each of its progress reports
 * (twice a second), the oldest dropped. Kept in memory only, while it runs and after a pause
 * until it ends.
 */
class SpeedLine(private val size: Int = SIZE) {
    private val ring = LongArray(size)
    private var count = 0

    @Synchronized
    fun add(bytesPerSecond: Long) {
        ring[count % size] = bytesPerSecond.coerceAtLeast(0)
        count++
    }

    /** Oldest first. */
    @Synchronized
    fun values(): List<Long> {
        val n = minOf(count, size)
        return List(n) { ring[(count - n + it) % size] }
    }

    companion object {
        /** A minute of reports. */
        const val SIZE = 120
    }
}
