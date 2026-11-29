package com.example.player

import android.net.Uri
import com.example.naming.FileTypes
import com.example.naming.TitleFormatter

enum class MediaOrigin {
    PHONE_DOWNLOAD,
    TORRENT_STREAM,
    PAIRED_COMPUTER
}

data class PlayableMediaItem(
    val mediaKey: String,
    val title: String,
    val fileName: String,
    val uri: Uri,
    val origin: MediaOrigin,
    val desktopId: String? = null,
    val infoHash: String? = null,
    val torrentFileIndex: Int? = null,
    val localPath: String? = null,
    val sizeBytes: Long = 0L,
    val isVideo: Boolean = FileTypes.isVideoFile(fileName),
    val resumePositionMs: Long = 0L,
    val durationMs: Long = 0L
) {
    companion object {
        fun cleanTitle(fileName: String, rawTitle: String? = null): String {
            return TitleFormatter.niceTitle(rawTitle, fileName)
        }
    }
}
