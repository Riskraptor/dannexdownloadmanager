package ke.co.kavangi.dannex.browser

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.core.readAtMost
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit

/**
 * The small pictures beside what a page holds: asked of the page's own sites, as the page did when
 * it showed them, only while their list is looked at. Kept in memory alone.
 */
class Thumbs(private val client: () -> OkHttpClient) {
    private val known = object : LruCache<String, Bitmap>(8 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = (value.byteCount / 1024).coerceAtLeast(1)
    }
    private val few = Semaphore(4)
    private val quick by lazy { client().newBuilder().callTimeout(12, TimeUnit.SECONDS).addNetworkInterceptor(SiteCookies).build() }

    fun now(url: String): Bitmap? = known.get(url)

    /** The picture at [url], asked for as [f]'s page does; null when there is none to show. */
    suspend fun of(url: String, f: PendingFile): Bitmap? = known.get(url) ?: withContext(Dispatchers.IO) {
        few.withPermit {
            runCatching {
                val request = Request.Builder().url(url).apply {
                    f.userAgent?.let { header("User-Agent", it) }
                    Referers.of(f.page, url)?.let { header("Referer", it) }
                    f.cookies?.let { header("Cookie", it) }
                }.build()
                quick.newCall(request).execute().use { r ->
                    if (!r.isSuccessful || r.body.contentLength() > MAX) return@use null
                    r.body.byteStream().readAtMost(MAX).takeIf { it.size <= MAX }?.let(::small)
                }
            }.getOrNull()
        }?.also { known.put(url, it) }
    }

    /** [bytes] as a picture no larger than a row needs. */
    private fun small(bytes: ByteArray): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        // A tracker's single dot isn't a picture of anything.
        if (size.outWidth < 24 || size.outHeight < 24) return null
        var by = 1
        while (minOf(size.outWidth, size.outHeight) / (by * 2) >= SIDE) by *= 2
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = by })
    }

    private companion object {
        const val MAX = 4 * 1024 * 1024
        const val SIDE = 160
    }
}
