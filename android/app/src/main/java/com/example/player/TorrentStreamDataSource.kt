package com.example.player

import android.net.Uri
import androidx.annotation.OptIn
import androidx.core.net.toUri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import com.example.torrent.LibtorrentController
import java.io.IOException
import java.io.RandomAccessFile
import kotlin.math.min

/**
 * Custom Media3 DataSource for `ddm-torrent://<infoHash>/<fileIndex>`.
 * Prioritizes sequential pieces ahead of the player's read cursor and waits smoothly
 * until the requested piece range has landed on disk.
 */
@OptIn(UnstableApi::class)
class TorrentStreamDataSource(
    private val torrentController: LibtorrentController
) : BaseDataSource(/* isNetwork = */ true) {

    private var currentUri: Uri? = null
    private var infoHash: String = ""
    private var fileIndex: Int = 0
    private var raf: RandomAccessFile? = null
    private var position: Long = 0L
    private var bytesRemaining: Long = C.LENGTH_UNSET.toLong()
    private var opened = false

    override fun open(dataSpec: DataSpec): Long {
        transferInitializing(dataSpec)
        val uri = dataSpec.uri
        currentUri = uri
        infoHash = uri.host.orEmpty()
        fileIndex = uri.pathSegments.firstOrNull()?.toIntOrNull() ?: 0
        position = dataSpec.position

        val torrent = torrentController.torrents.value.firstOrNull { it.infoHash == infoHash }
            ?: throw IOException("Torrent not found: $infoHash")
        val fileItem = torrent.files.firstOrNull { it.index == fileIndex }
            ?: throw IOException("File index $fileIndex not found in torrent")

        torrentController.prioritizeForStreaming(infoHash, fileIndex, position)

        val diskFile = torrentController.resolveFileOnDisk(infoHash, fileIndex)
            ?: throw IOException("Torrent file path unavailable")

        // Wait briefly for libtorrent to allocate the file on disk
        val deadline = System.currentTimeMillis() + 15_000L
        while (!diskFile.exists() && System.currentTimeMillis() < deadline) {
            Thread.sleep(100L)
        }
        if (!diskFile.exists()) {
            throw IOException("Torrent file not allocated yet")
        }

        raf = RandomAccessFile(diskFile, "r")
        val totalLen = fileItem.sizeBytes
        bytesRemaining = if (dataSpec.length != C.LENGTH_UNSET.toLong()) {
            dataSpec.length
        } else {
            (totalLen - position).coerceAtLeast(0L)
        }
        opened = true
        transferStarted(dataSpec)
        return bytesRemaining
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (bytesRemaining == 0L) return C.RESULT_END_OF_INPUT

        val toRead = if (bytesRemaining == C.LENGTH_UNSET.toLong()) {
            length
        } else {
            min(length.toLong(), bytesRemaining).toInt()
        }

        torrentController.prioritizeForStreaming(infoHash, fileIndex, position)

        val deadline = System.currentTimeMillis() + 25_000L
        while (!torrentController.isRangeAvailable(infoHash, fileIndex, position, toRead)) {
            if (System.currentTimeMillis() >= deadline) {
                throw IOException("Timed out waiting for torrent pieces at offset $position")
            }
            Thread.sleep(120L)
        }

        val reader = raf ?: throw IOException("Stream closed")
        reader.seek(position)
        val read = reader.read(buffer, offset, toRead)
        if (read == -1) return C.RESULT_END_OF_INPUT

        position += read
        if (bytesRemaining != C.LENGTH_UNSET.toLong()) {
            bytesRemaining -= read
        }
        bytesTransferred(read)
        return read
    }

    override fun getUri(): Uri? = currentUri

    override fun close() {
        currentUri = null
        runCatching { raf?.close() }
        raf = null
        if (opened) {
            opened = false
            transferEnded()
        }
    }

    class Factory(
        private val torrentController: LibtorrentController
    ) : DataSource.Factory {
        override fun createDataSource(): DataSource = TorrentStreamDataSource(torrentController)
    }

    companion object {
        const val SCHEME = "ddm-torrent"

        fun buildUri(infoHash: String, fileIndex: Int): Uri {
            return "$SCHEME://$infoHash/$fileIndex".toUri()
        }
    }
}
