package ke.co.kavangi.dannex.player

import android.content.Context
import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.torrent.TorrentEngine
import java.io.File
import java.io.IOException
import java.io.InterruptedIOException
import java.io.RandomAccessFile

/**
 * A torrent's file read while it downloads (`ddm-torrent://<hash>/<index>`): each read waits
 * until the piece it needs is here, the pieces ahead of it asked for first.
 */
@UnstableApi
class TorrentDataSource(private val engine: TorrentEngine) : BaseDataSource(true) {
    private var uri: Uri? = null
    private var hash = ""
    private var index = 0
    private var file: RandomAccessFile? = null
    private var position = 0L
    private var remaining = 0L

    override fun open(dataSpec: DataSpec): Long {
        transferInitializing(dataSpec)
        uri = dataSpec.uri
        hash = dataSpec.uri.host.orEmpty()
        index = dataSpec.uri.pathSegments.firstOrNull()?.toIntOrNull() ?: throw IOException("no file index")
        val size = engine.fileSize(hash, index)
        if (size < 0) throw IOException("torrent $hash isn't here")
        position = dataSpec.position
        remaining = if (dataSpec.length != C.LENGTH_UNSET.toLong()) dataSpec.length else size - position
        engine.readAhead(hash, index, position)
        val path: File = engine.fileOf(hash, index) ?: throw IOException("no such file")
        // libtorrent makes the file when its first piece is written.
        waitFor { path.exists() }
        file = RandomAccessFile(path, "r")
        transferStarted(dataSpec)
        return remaining
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (remaining <= 0) return C.RESULT_END_OF_INPUT
        val want = minOf(length.toLong(), remaining).toInt()
        engine.readAhead(hash, index, position)
        var can = 0
        waitFor {
            can = engine.readable(hash, index, position, want)
            can > 0
        }
        val f = file ?: throw IOException("closed")
        f.seek(position)
        val n = f.read(buffer, offset, can)
        if (n < 0) return C.RESULT_END_OF_INPUT
        position += n
        remaining -= n
        bytesTransferred(n)
        return n
    }

    /** Wait (interruptibly: the player cancels a load by interrupting it) until [ready]. */
    private fun waitFor(ready: () -> Boolean) {
        while (!ready()) {
            try {
                Thread.sleep(100)
            } catch (e: InterruptedException) {
                Thread.currentThread().interrupt()
                throw InterruptedIOException()
            }
        }
    }

    override fun getUri(): Uri? = uri

    override fun close() {
        runCatching { file?.close() }
        file = null
        if (uri != null) {
            uri = null
            transferEnded()
        }
    }
}

/**
 * The player's sources: a torrent's file ([TorrentDataSource]), a paired computer's finished
 * download (HTTPS trusting that computer alone, with its token), anything else as Media3 reads
 * it (files, content addresses, the web).
 */
@UnstableApi
class DdmDataSourceFactory(private val context: Context, private val graph: Graph) : DataSource.Factory {
    private val default = DefaultDataSource.Factory(context)

    override fun createDataSource(): DataSource = Routing()

    private inner class Routing : DataSource {
        private var current: DataSource? = null
        private val listeners = mutableListOf<TransferListener>()

        override fun addTransferListener(listener: TransferListener) {
            listeners += listener
        }

        override fun open(dataSpec: DataSpec): Long {
            val src: DataSource
            var spec = dataSpec
            when (dataSpec.uri.scheme) {
                Media.TORRENT -> src = TorrentDataSource(graph.torrents)
                Media.REMOTE -> {
                    val ca = dataSpec.uri.host.orEmpty()
                    val id = dataSpec.uri.pathSegments.firstOrNull() ?: throw IOException("no download id")
                    val target = graph.computers.target(ca) ?: throw IOException("not paired")
                    val http = OkHttpDataSource.Factory(graph.client.clientFor(target))
                        .setDefaultRequestProperties(mapOf("Authorization" to "Bearer ${target.token}"))
                    src = http.createDataSource()
                    spec = dataSpec.buildUpon().setUri(Uri.parse("${target.baseUrl}/api/file/$id")).build()
                }
                else -> src = default.createDataSource()
            }
            listeners.forEach(src::addTransferListener)
            current = src
            return src.open(spec)
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            current?.read(buffer, offset, length) ?: C.RESULT_END_OF_INPUT

        override fun getUri(): Uri? = current?.uri

        override fun getResponseHeaders(): Map<String, List<String>> = current?.responseHeaders ?: emptyMap()

        override fun close() {
            current?.close()
            current = null
        }
    }
}
