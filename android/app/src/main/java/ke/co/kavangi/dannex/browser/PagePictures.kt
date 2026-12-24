package ke.co.kavangi.dannex.browser

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Rect
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.view.PixelCopy
import android.webkit.WebView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/**
 * The tabs' small pictures (in the cache: Settings may clear them, they are taken again) and the
 * sites' icons. Nothing of a private tab is written to the phone's storage.
 */
class PagePictures(private val tabs: File, private val icons: File, private val scope: CoroutineScope) {
    private val known = LruCache<String, Bitmap>(120)

    /** Where the page shows in the window, between the bars (the screen says). */
    internal var clip: Rect? = null

    private fun file(id: Long) = File(tabs, "$id.jpg")

    /** A picture of [t]'s page in [w], as it stands on the screen now. */
    internal fun take(t: Tab, w: WebView) {
        val at = IntArray(2).also { w.getLocationInWindow(it) }
        val shown = Rect(at[0], at[1], at[0] + w.width, at[1] + w.height)
        clip?.let { if (!shown.intersect(it)) return }
        if (shown.width() < 50 || shown.height() < 50) return
        val scale = minOf(1f, WIDTH / shown.width().toFloat())
        // The top of the page, as tall as a tile is: the rest wouldn't be seen.
        shown.bottom = minOf(shown.bottom, shown.top + (shown.width() * TALL).toInt())
        val into = runCatching {
            Bitmap.createBitmap((shown.width() * scale).toInt().coerceAtLeast(1), (shown.height() * scale).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        }.getOrNull() ?: return
        val window = activity(w.context)?.window
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && window != null) {
            // What is on the screen itself: a playing video and drawn graphics included.
            runCatching {
                PixelCopy.request(window, shown, into, { if (it == PixelCopy.SUCCESS) keep(t, into) }, Handler(Looper.getMainLooper()))
            }
        } else {
            runCatching {
                val canvas = Canvas(into)
                canvas.scale(scale, scale)
                canvas.translate(-w.scrollX.toFloat(), -w.scrollY.toFloat())
                w.draw(canvas)
                keep(t, into)
            }
        }
    }

    private fun keep(t: Tab, b: Bitmap) {
        t.picture = b
        if (t.isPrivate) return
        scope.launch(Dispatchers.IO) {
            runCatching {
                tabs.mkdirs()
                file(t.id).outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 78, it) }
            }
        }
    }

    /** [t]'s picture of before, read once the grid wants it. */
    suspend fun load(t: Tab) {
        if (t.picture != null || t.isPrivate || t.isStart) return
        val b = withContext(Dispatchers.IO) { runCatching { BitmapFactory.decodeFile(file(t.id).path) }.getOrNull() } ?: return
        if (t.picture == null) t.picture = b
    }

    fun forget(id: Long) {
        scope.launch(Dispatchers.IO) { file(id).delete() }
    }

    /** Pictures of tabs that aren't there any more. */
    fun keepOnly(ids: Set<Long>) {
        tabs.listFiles()?.forEach { if (it.nameWithoutExtension.toLongOrNull() !in ids) it.delete() }
        // Icons of sites not seen for long make room.
        icons.listFiles()?.takeIf { it.size > MAX_ICONS }?.sortedByDescending { it.lastModified() }?.drop(MAX_ICONS)?.forEach { it.delete() }
    }

    // ---- icons ------------------------------------------------------------------------------

    private fun iconFile(host: String) = File(icons, okio.ByteString.run { host.encodeUtf8() }.sha256().hex().take(32) + ".png")

    /** [host]'s icon, as its page gave it; a larger one takes a smaller one's place. */
    internal fun icon(host: String, icon: Bitmap, isPrivate: Boolean) {
        val had = known.get(host)
        if (had != null && had.width > icon.width) return
        if (isPrivate) return
        known.put(host, icon)
        scope.launch(Dispatchers.IO) {
            runCatching {
                icons.mkdirs()
                iconFile(host).outputStream().use { icon.compress(Bitmap.CompressFormat.PNG, 100, it) }
            }
        }
    }

    /** [host]'s icon if one is here already (never asked of the network). */
    suspend fun iconOf(host: String): Bitmap? = known.get(host) ?: withContext(Dispatchers.IO) {
        runCatching { BitmapFactory.decodeFile(iconFile(host).path) }.getOrNull()
    }?.also { known.put(host, it) }

    fun iconNow(host: String): Bitmap? = known.get(host)

    fun clearIcons() {
        known.evictAll()
        scope.launch(Dispatchers.IO) { icons.deleteRecursively() }
    }

    private companion object {
        const val WIDTH = 480f
        const val TALL = 1.35f
        const val MAX_ICONS = 500
    }
}

/** The activity [context] belongs to, if it does. */
internal fun activity(context: Context?): Activity? {
    var c = context
    while (c is ContextWrapper) {
        if (c is Activity) return c
        c = c.baseContext
    }
    return null
}
