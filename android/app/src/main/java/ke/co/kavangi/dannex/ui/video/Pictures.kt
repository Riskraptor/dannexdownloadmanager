package ke.co.kavangi.dannex.ui.video

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.downloads.Calls
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import ke.co.kavangi.dannex.video.Address
import ke.co.kavangi.dannex.video.Pieces
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException

/**
 * The videos' own pictures while a sheet is open: in memory only (a private tab's leave nothing
 * on the phone), a few at a time, made no larger than they are shown.
 */
class Pictures(private val http: OkHttpClient) {
    private val known = object : LinkedHashMap<String, ImageBitmap>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ImageBitmap>?) = size > 60
    }
    private val turns = Semaphore(4)

    /** The picture at [url], about [width] pixels wide; null when there is none to be had. */
    suspend fun of(url: String, width: Int): ImageBitmap? {
        if (!Address.valid(url)) return null
        val key = "$width $url"
        synchronized(known) { known[key] }?.let { return it }
        val bytes = turns.withPermit { withTimeoutOrNull(15_000) { fetch(url) } } ?: return null
        val made = withContext(Dispatchers.Default) { decode(bytes, width) } ?: return null
        synchronized(known) { known[key] = made }
        return made
    }

    private suspend fun fetch(url: String): ByteArray? = withContext(Dispatchers.IO) {
        val calls = Calls()
        try {
            calls.during { calls.answer(http.newCall(Request.Builder().url(url).build())).use { res -> if (res.isSuccessful) Pieces.readAtMost(res, MOST) else null } }
        } catch (e: CancellationException) {
            throw e
        } catch (_: IOException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
    }

    private fun decode(b: ByteArray, width: Int): ImageBitmap? = try {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(b, 0, b.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) {
            null
        } else {
            var by = 1
            while (bounds.outWidth / (by * 2) >= width || bounds.outWidth.toLong() * bounds.outHeight / (by.toLong() * by) > 4_000_000) by *= 2
            BitmapFactory.decodeByteArray(b, 0, b.size, BitmapFactory.Options().apply { inSampleSize = by })?.asImageBitmap()
        }
    } catch (_: OutOfMemoryError) {
        null
    }

    private companion object {
        const val MOST = 6 * 1024 * 1024
    }
}

/** Where pictures come from; null: none are asked for (a test's). */
val LocalPictures = staticCompositionLocalOf<(suspend (String, Int) -> ImageBitmap?)?> { null }

/** A video's picture, the night band with a sign until it is there (or when it has none); [over]: what is written on it. */
@Composable
fun Picture(url: String?, width: Dp, modifier: Modifier = Modifier, corner: Dp = 14.dp, sound: Boolean = false, over: @Composable BoxScope.() -> Unit = {}) {
    val source = LocalPictures.current
    val pixels = with(androidx.compose.ui.platform.LocalDensity.current) { width.roundToPx() }
    val picture by produceState<ImageBitmap?>(null, url, source) { value = if (url == null || source == null) null else source(url, pixels) }
    Box(modifier.clip(RoundedCornerShape(corner)).background(Ddm.colors.skyBrush()), contentAlignment = Alignment.Center) {
        val p = picture
        if (p != null) {
            Image(p, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else {
            Icon(if (sound) Icons.Rounded.MusicNote else Icons.Rounded.PlayArrow, contentDescription = null, tint = Ddm.colors.onSkySecondary, modifier = Modifier.size(if (width > 100.dp) 44.dp else 24.dp))
        }
        over()
    }
}

/** A few words on a picture (its length, LIVE), readable on any. */
@Composable
fun BoxScope.OnPicture(text: String, live: Boolean = false) {
    val c = Ddm.colors
    Text(
        text,
        style = MaterialTheme.typography.labelSmall.copy(fontFeatureSettings = "tnum"),
        color = if (live) c.onAction else c.onSky,
        modifier = Modifier.align(Alignment.BottomEnd).padding(6.dp).clip(RoundedCornerShape(6.dp))
            .background(if (live) c.action else c.sky.copy(alpha = 0.86f)).padding(horizontal = 6.dp, vertical = 2.dp),
    )
}
