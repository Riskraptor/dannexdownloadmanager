package ke.co.kavangi.dannex.browser

import java.util.TimeZone
import java.util.concurrent.TimeUnit

/** What the shield stopped, day by day; counted on the web view's own threads, written down now and then. */
class ShieldFigures(
    private val clock: () -> Long = System::currentTimeMillis,
    private val offsetMs: (Long) -> Long = { TimeZone.getDefault().getOffset(it).toLong() },
) {
    private val lock = Any()
    private var pending = 0

    /** Today, as a number of days (the phone's own midnight). */
    fun today(): Long = dayOf(clock())

    fun dayOf(at: Long): Long = Math.floorDiv(at + offsetMs(at), TimeUnit.DAYS.toMillis(1))

    fun stopped() = synchronized(lock) { pending++ }

    /** What was counted since this was last asked, to be written down. */
    fun take(): Int = synchronized(lock) { pending.also { pending = 0 } }
}

/**
 * What a request is for, as block lists name it. The web view tells only the address and its
 * headers; the standard `Sec-Fetch-Dest` says it outright where it is there, then what is
 * accepted, then the address's ending.
 */
object RequestKind {
    private val BY_DEST = mapOf(
        "script" to "script", "worker" to "script", "sharedworker" to "script", "serviceworker" to "script", "style" to "stylesheet", "image" to "image",
        "font" to "font", "iframe" to "sub_frame", "frame" to "sub_frame", "video" to "media", "audio" to "media", "track" to "media",
        "object" to "object", "embed" to "object", "empty" to "xmlhttprequest", "manifest" to "other",
    )
    private val BY_EXT = mapOf(
        "js" to "script", "mjs" to "script", "css" to "stylesheet",
        "png" to "image", "jpg" to "image", "jpeg" to "image", "gif" to "image", "webp" to "image", "svg" to "image", "avif" to "image", "ico" to "image",
        "woff" to "font", "woff2" to "font", "ttf" to "font", "otf" to "font",
        "mp4" to "media", "webm" to "media", "mp3" to "media", "m4a" to "media", "m3u8" to "xmlhttprequest", "json" to "xmlhttprequest",
        "html" to "sub_frame", "htm" to "sub_frame",
    )

    fun of(url: String, headers: Map<String, String>, main: Boolean): String {
        if (main) return "main_frame"
        fun h(name: String) = headers.entries.firstOrNull { it.key.equals(name, ignoreCase = true) }?.value?.lowercase().orEmpty()
        BY_DEST[h("Sec-Fetch-Dest")]?.let { return it }
        val accept = h("Accept")
        return when {
            accept.startsWith("text/html") -> "sub_frame"
            accept.startsWith("text/css") -> "stylesheet"
            accept.startsWith("image/") -> "image"
            else -> BY_EXT[Recognise.ext(url)] ?: if (accept.contains("json") || h("X-Requested-With") == "xmlhttprequest") "xmlhttprequest" else "other"
        }
    }
}
