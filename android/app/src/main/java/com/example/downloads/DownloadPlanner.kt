package com.example.downloads

import kotlinx.serialization.Serializable
import java.util.Locale
import kotlin.math.min

/**
 * Pure Kotlin download planning and formatting utilities (fully unit-testable without Android).
 */
@Serializable
data class DownloadSegment(
    val index: Int,
    val startByte: Long,
    val endByte: Long,
    val downloadedBytes: Long = 0L
) {
    val currentOffset: Long get() = startByte + downloadedBytes
    val totalLength: Long get() = if (endByte >= startByte) endByte - startByte + 1 else 0L
    val isComplete: Boolean get() = endByte >= startByte && currentOffset > endByte
}

object DownloadPlanner {

    private const val MIN_SPLIT_SIZE_BYTES = 256L * 1024L

    /**
     * Splits [totalBytes] into at most [requestedConnections] contiguous segments when
     * [acceptsRanges] is true and the file is large enough to benefit from multi-connection transfer.
     */
    fun planSegments(
        totalBytes: Long,
        requestedConnections: Int,
        acceptsRanges: Boolean
    ): List<DownloadSegment> {
        if (totalBytes <= 0L) {
            return listOf(DownloadSegment(index = 0, startByte = 0L, endByte = -1L, downloadedBytes = 0L))
        }
        val count = if (!acceptsRanges || totalBytes < MIN_SPLIT_SIZE_BYTES) {
            1
        } else {
            requestedConnections.coerceIn(1, 8).let { desired ->
                val maxByChunk = (totalBytes / MIN_SPLIT_SIZE_BYTES).toInt().coerceAtLeast(1)
                min(desired, maxByChunk)
            }
        }
        if (count == 1) {
            return listOf(DownloadSegment(index = 0, startByte = 0L, endByte = totalBytes - 1L))
        }

        val chunkSize = totalBytes / count
        return (0 until count).map { idx ->
            val start = idx * chunkSize
            val end = if (idx == count - 1) totalBytes - 1L else (start + chunkSize - 1L)
            DownloadSegment(index = idx, startByte = start, endByte = end)
        }
    }

    /**
     * Exponential retry delay in milliseconds: 2s, 4s, 8s, 16s, 32s, 60s.
     */
    fun retryDelayMillis(attempt: Int): Long {
        if (attempt <= 0) return 2_000L
        val seconds = when {
            attempt >= 5 -> 60L
            else -> 1L shl attempt // 2, 4, 8, 16
        }.coerceAtMost(60L)
        return seconds * 1_000L
    }

    /**
     * Polling backoff in milliseconds when a paired computer is unreachable: 2, 4, 8, 16, 32, 60s.
     */
    fun unreachableBackoffMillis(consecutiveFailures: Int): Long {
        if (consecutiveFailures <= 0) return 1_000L
        val seconds = (1L shl consecutiveFailures.coerceAtMost(6)).coerceAtMost(60L)
        return seconds * 1_000L
    }

    fun computeEtaSeconds(totalBytes: Long, downloadedBytes: Long, speedBytesPerSec: Long): Long? {
        if (totalBytes <= 0L || speedBytesPerSec <= 0L) return null
        val remaining = (totalBytes - downloadedBytes).coerceAtLeast(0L)
        if (remaining == 0L) return 0L
        return remaining / speedBytesPerSec
    }

    fun formatBytes(bytes: Long): String {
        if (bytes < 0L) return "0 B"
        if (bytes < 1024L) return "$bytes B"
        val units = arrayOf("KB", "MB", "GB", "TB")
        var value = bytes.toDouble()
        var unitIdx = -1
        while (value >= 1024.0 && unitIdx < units.lastIndex) {
            value /= 1024.0
            unitIdx++
        }
        return if (value >= 100) {
            String.format(Locale.US, "%.0f %s", value, units[unitIdx])
        } else {
            String.format(Locale.US, "%.1f %s", value, units[unitIdx])
        }
    }

    fun formatSpeed(bytesPerSec: Long): String {
        if (bytesPerSec <= 0L) return "0 B/s"
        return "${formatBytes(bytesPerSec)}/s"
    }

    fun formatDuration(seconds: Long): String {
        val safe = seconds.coerceAtLeast(0L)
        val hours = safe / 3600L
        val mins = (safe % 3600L) / 60L
        val secs = safe % 60L
        return when {
            hours > 0L -> String.format(Locale.US, "%dh %02dm", hours, mins)
            mins > 0L -> String.format(Locale.US, "%dm %02ds", mins, secs)
            else -> String.format(Locale.US, "%ds", secs)
        }
    }
}
