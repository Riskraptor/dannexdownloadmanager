package ke.co.kavangi.dannex.core

/** How long to wait before trying again, after failures in a row: 2, 4, 8, 16, 32, then 60 s. */
object Backoff {
    const val MAX_MS = 60_000L

    /** The wait after [failures] failures in a row (0: none yet). */
    fun after(failures: Int): Long {
        if (failures <= 0) return 0
        val seconds = 1L shl failures.coerceAtMost(6)
        return (seconds * 1000).coerceAtMost(MAX_MS)
    }
}
