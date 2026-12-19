package ke.co.kavangi.dannex.ui.phone

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import android.media.ThumbnailUtils
import android.net.Uri
import android.os.Build
import android.util.LruCache
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.io.File
import java.io.InputStream
import java.util.concurrent.ConcurrentHashMap

/** Where the list's tiles get their pictures (the picture tests give made-up ones). */
val LocalPictures = staticCompositionLocalOf<Pictures> { Thumbs }

interface Pictures {
    /** The picture of [d]'s tile if it was made already: shown with the row's first frame. */
    fun known(d: DownloadEntity, px: Int): ImageBitmap?

    /** [d]'s own picture, [px] square, or null when it has none. */
    suspend fun of(context: Context, d: DownloadEntity, px: Int): ImageBitmap?
}

/**
 * Small pictures of finished files: a video's frame a little way in, an image itself, a song's
 * cover. Read off the screen's thread, two at a time, and kept in memory while there is room;
 * a file without one is asked once.
 */
object Thumbs : Pictures {
    private val kept = object : LruCache<String, Bitmap>(KEPT_BYTES) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }
    private val none: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap())
    private val turn = Semaphore(2)

    private fun key(d: DownloadEntity, px: Int) = "${d.id}:${d.finishedAt}:${d.fileName}:$px"

    private fun has(d: DownloadEntity) =
        d.state == DownloadState.DONE && MediaKinds.kind(d.fileName).let { it == MediaKinds.Kind.VIDEO || it == MediaKinds.Kind.IMAGE || it == MediaKinds.Kind.AUDIO }

    override fun known(d: DownloadEntity, px: Int): ImageBitmap? = if (has(d)) kept.get(key(d, px))?.asImageBitmap() else null

    override suspend fun of(context: Context, d: DownloadEntity, px: Int): ImageBitmap? {
        if (!has(d)) return null
        val key = key(d, px)
        kept.get(key)?.let { return it.asImageBitmap() }
        if (key in none) return null
        return withContext(Dispatchers.IO) {
            turn.withPermit {
                kept.get(key) ?: runCatching { make(context, d, px) }.getOrNull()?.let { whole ->
                    ThumbnailUtils.extractThumbnail(whole, px, px).also { kept.put(key, it) }
                }
            }
        }?.asImageBitmap().also { if (it == null) none += key }
    }

    private fun make(context: Context, d: DownloadEntity, px: Int): Bitmap? {
        val file = File(d.dir, d.fileName).takeIf { d.treeUri == null && it.canRead() }
        val uri = d.contentUri?.let(Uri::parse)
        if (file == null && uri == null) return null
        fun open(): InputStream? = file?.inputStream() ?: uri?.let(context.contentResolver::openInputStream)
        return when (MediaKinds.kind(d.fileName)) {
            MediaKinds.Kind.IMAGE -> image(context, file, uri, px, ::open)
            else -> {
                val media = MediaMetadataRetriever()
                try {
                    if (file != null) media.setDataSource(file.path) else media.setDataSource(context, uri)
                    if (MediaKinds.isAudio(d.fileName)) {
                        media.embeddedPicture?.let { scaled(px) { java.io.ByteArrayInputStream(it) } }
                    } else {
                        frame(media, px)
                    }
                } finally {
                    media.release()
                }
            }
        }
    }

    /** A frame some way in: the first ones are often black. */
    private fun frame(media: MediaMetadataRetriever, px: Int): Bitmap? {
        val long = media.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0
        val at = minOf(long / 8, 20_000L) * 1_000
        val sync = MediaMetadataRetriever.OPTION_CLOSEST_SYNC
        // Large enough that the square cut from its middle fills the tile.
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) media.getScaledFrameAtTime(at, sync, px * 2, px * 2) else media.getFrameAtTime(at, sync)
    }

    private fun image(context: Context, file: File?, uri: Uri?, px: Int, open: () -> InputStream?): Bitmap? {
        // Android 9 and later turn a photo the way the camera was held.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val source = if (file != null) ImageDecoder.createSource(file) else ImageDecoder.createSource(context.contentResolver, uri ?: return null)
            return ImageDecoder.decodeBitmap(source) { d, info, _ ->
                d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val least = minOf(info.size.width, info.size.height)
                if (least > px) d.setTargetSize((info.size.width.toLong() * px / least).toInt().coerceAtLeast(1), (info.size.height.toLong() * px / least).toInt().coerceAtLeast(1))
            }
        }
        return scaled(px, open)
    }

    private fun scaled(px: Int, open: () -> InputStream?): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open()?.use { BitmapFactory.decodeStream(it, null, size) }
        var step = 1
        while (minOf(size.outWidth, size.outHeight) / (step * 2) >= px) step *= 2
        return open()?.use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = step }) }
    }

    private const val KEPT_BYTES = 12 shl 20
}
