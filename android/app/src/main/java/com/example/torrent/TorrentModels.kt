package com.example.torrent

import com.example.naming.FileTypes
import kotlinx.serialization.Serializable
import kotlin.math.max
import kotlin.math.min

enum class TorrentUiStatus {
    CHECKING,
    DOWNLOADING_METADATA,
    DOWNLOADING,
    SEEDING,
    PAUSED,
    COMPLETED,
    ERROR
}

@Serializable
data class TorrentFileItem(
    val index: Int,
    val path: String,
    val name: String,
    val sizeBytes: Long,
    val downloadedBytes: Long = 0L,
    val selected: Boolean = true
) {
    val isPlayableMedia: Boolean get() = FileTypes.isPlayableMedia(name)
    val isVideo: Boolean get() = FileTypes.isVideoFile(name)
}

data class TorrentItem(
    val infoHash: String,
    val name: String,
    val totalBytes: Long,
    val downloadedBytes: Long,
    val downloadRate: Long,
    val uploadRate: Long,
    val seeds: Int,
    val peers: Int,
    val status: TorrentUiStatus,
    val files: List<TorrentFileItem>,
    val saveDir: String,
    val isStreaming: Boolean = false,
    val errorMessage: String? = null
)

data class StreamingPieceWindow(
    val headerPieces: IntRange,
    val footerPieces: IntRange,
    val lookaheadPieces: IntRange
)

/**
 * Pure Kotlin piece-priority planner for streaming video files while a torrent downloads.
 * Prioritizes the file's first and last pieces first (for MP4 moov atoms / MKV cues),
 * then a sequential lookahead window ahead of the player's current read position.
 */
object TorrentStreamPlanner {

    fun planStreamingPieces(
        fileFirstPiece: Int,
        fileLastPiece: Int,
        currentPiece: Int,
        lookaheadCount: Int = 12
    ): StreamingPieceWindow {
        if (fileLastPiece < fileFirstPiece) {
            return StreamingPieceWindow(IntRange.EMPTY, IntRange.EMPTY, IntRange.EMPTY)
        }
        val totalPieces = fileLastPiece - fileFirstPiece + 1
        val headerCount = max(2, min(6, totalPieces / 50))
        val footerCount = max(1, min(4, totalPieces / 100))

        val headerEnd = min(fileLastPiece, fileFirstPiece + headerCount - 1)
        val footerStart = max(fileFirstPiece, fileLastPiece - footerCount + 1)

        val cursor = currentPiece.coerceIn(fileFirstPiece, fileLastPiece)
        val lookaheadEnd = min(fileLastPiece, cursor + lookaheadCount - 1)

        return StreamingPieceWindow(
            headerPieces = fileFirstPiece..headerEnd,
            footerPieces = footerStart..fileLastPiece,
            lookaheadPieces = cursor..lookaheadEnd
        )
    }
}
