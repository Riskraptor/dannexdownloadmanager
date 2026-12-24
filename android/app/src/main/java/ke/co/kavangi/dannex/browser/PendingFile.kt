package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.core.readAtMost
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import ke.co.kavangi.dannex.video.PageMedia
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * A file a page gives, before the person says yes: what it is, and what its site needs to give it
 * again (the page's cookies, the browser's name, the page itself).
 */
data class PendingFile(
    val url: String,
    val name: String,
    val size: Long = -1,
    val mime: String? = null,
    val page: String? = null,
    val title: String? = null,
    val cookies: String? = null,
    val userAgent: String? = null,
    val headers: Map<String, String> = emptyMap(),
    /** It came as the answer to a form: asking for its address again may give something else. */
    val posted: Boolean = false,
    val isPrivate: Boolean = false,
    /** A file the page made itself: here already, or on its way. */
    val made: MadeFile? = null,
) {
    /** Never an address or a cookie in a log or a crash report. */
    override fun toString(): String = "PendingFile($mime)"
}

/**
 * A file a page made itself (`blob:`, `data:`); it can't be asked for twice. The app takes it in
 * piece by piece ([next] asks the page for one): the first [HOLD] bytes at once, since the page
 * may go any moment, the rest only once the person saves it ([want]); nothing at all before they
 * look at its tab ([look]). A piece nobody asked for ends it. [from]: the tab whose page gives it;
 * [needsPage]: the bytes are with that page, and gone with it.
 */
class MadeFile(val key: String, val file: File, val from: Long = 0, val needsPage: Boolean = true, private val next: () -> Unit = {}) {
    enum class State {
        COMING,

        /** The first part is here; the page keeps the rest until the person saves it. */
        WAITING,
        HERE,

        /** The page didn't give it, or it isn't wanted any more: nothing of it is left. */
        BROKEN,

        /** The phone has no room for it. */
        FULL,
    }

    private val _state = MutableStateFlow(State.COMING)
    val state: StateFlow<State> = _state
    private val _size = MutableStateFlow(0L)

    /** The bytes that are here. */
    val size: StateFlow<Long> = _size

    /** How large the page says it is; -1 until it does. */
    @Volatile
    var whole = -1L
        private set

    /** The person said yes. */
    private var wanted = false

    /** The person saw its tab. */
    private var seen = false

    /** A piece was asked for, and hasn't come yet. */
    private var due = false

    /** The page has it, [bytes] large: the first piece is asked for. */
    @Synchronized
    fun begins(bytes: Long) {
        if (_state.value != State.COMING || whole >= 0) return
        whole = bytes.coerceAtLeast(0)
        if (whole > MAX) end(State.FULL) else if (seen) ask()
    }

    /** The person looks at its tab: its beginning may come. */
    @Synchronized
    fun look() {
        if (seen) return
        seen = true
        if (_state.value == State.COMING && whole >= 0) ask()
    }

    private fun ask() {
        due = true
        next()
    }

    /** The piece that was asked for; [last]: there is no more of it. */
    @Synchronized
    fun add(bytes: ByteArray, last: Boolean = false) {
        if (_state.value != State.COMING) return
        if (!due) return end(State.BROKEN)
        due = false
        if (!write(bytes)) return
        when {
            last -> _state.value = State.HERE
            // Nothing, and not the end either: it would go on like that for ever.
            bytes.isEmpty() -> end(State.BROKEN)
            wanted || _size.value < HOLD -> ask()
            else -> _state.value = State.WAITING
        }
    }

    /** All of it at once (it was written out in an address). */
    @Synchronized
    fun all(bytes: ByteArray) {
        if (_state.value != State.COMING || !due) return
        due = false
        if (bytes.size > HOLD) return end(State.BROKEN)
        whole = bytes.size.toLong()
        if (write(bytes)) _state.value = State.HERE
    }

    private fun write(bytes: ByteArray): Boolean {
        val free = file.parentFile?.usableSpace ?: 0
        if (_size.value + bytes.size > MAX || free < bytes.size + ROOM) {
            end(State.FULL)
            return false
        }
        return runCatching { java.io.FileOutputStream(file, true).use { it.write(bytes) } }
            .onSuccess { _size.value += bytes.size }.onFailure { end(State.FULL) }.isSuccess
    }

    /** The person saves it: the rest may come. */
    @Synchronized
    fun want() {
        wanted = true
        if (_state.value != State.WAITING) return
        _state.value = State.COMING
        ask()
    }

    /** Not wanted, or not to be had: no bytes of it stay, and none are taken any more. */
    @Synchronized
    fun drop() = end(State.BROKEN)

    private fun end(how: State) {
        if (_state.value != State.FULL) _state.value = how
        file.delete()
    }

    companion object {
        /** What is taken in of a file before the person says yes. */
        const val HOLD = 64L * 1024 * 1024
        private const val MAX = 4L * 1024 * 1024 * 1024
        private const val ROOM = 64L * 1024 * 1024

        /** Where they are kept until they are saved. */
        fun folder(cacheDir: File) = File(cacheDir, "browser/made")
    }
}

/** What a server says of a file when only its first byte is asked for. */
data class Looked(val size: Long = -1, val mime: String? = null, val name: String? = null, val url: String? = null, val ok: Boolean = true, val stream: StreamLook? = null)

/** Asks about files found in pages: how large, of what type, how long. Only when the person looks at the list. */
class FileLook(private val client: () -> OkHttpClient) {

    private val quick by lazy {
        client().newBuilder().callTimeout(15, TimeUnit.SECONDS).followRedirects(true).followSslRedirects(true).addNetworkInterceptor(SiteCookies).build()
    }

    private fun request(url: String, f: PendingFile, range: Boolean): Request? = runCatching {
        Request.Builder().url(url).apply {
            f.userAgent?.let { header("User-Agent", it) }
            f.cookies?.let { header("Cookie", it) }
            Referers.of(f.page, url)?.let { header("Referer", it) }
            // What the page itself sent for it, when that was seen, is what its site knows.
            f.headers.forEach { (k, v) -> header(k, v) }
            if (range) header("Range", "bytes=0-0")
        }.build()
    }.getOrNull()

    /** What [f]'s server says of it; null when it doesn't answer. */
    suspend fun look(f: PendingFile, kind: PageMedia.Kind? = null): Looked? = withContext(Dispatchers.IO) {
        val stream = kind == PageMedia.Kind.STREAM
        val request = request(f.url, f, range = !stream) ?: return@withContext null
        runCatching {
            quick.newCall(request).execute().use { r ->
                val mime = r.header("Content-Type")?.substringBefore(';')?.trim()?.takeIf { it.isNotEmpty() }
                val name = r.header("Content-Disposition")?.let { Naming.dispositionName(it) }?.let { Naming.sanitize(it) }
                val list = if (stream && r.isSuccessful) {
                    r.body.byteStream().readAtMost(MAX_LIST).toString(Charsets.UTF_8).let { StreamLook.read(it, r.request.url.toString()) }
                } else {
                    null
                }
                Looked(if (stream) -1 else sizeOf(r), mime, name, r.request.url.toString(), r.isSuccessful, list)
            }
        }.getOrNull()
    }

    private fun sizeOf(r: Response): Long = when {
        !r.isSuccessful -> -1
        r.code == 206 -> r.header("Content-Range")?.substringAfterLast('/')?.trim()?.toLongOrNull() ?: -1
        else -> r.header("Content-Length")?.toLongOrNull() ?: -1
    }

    companion object {
        private const val MAX_LIST = 4 * 1024 * 1024

        /** [find] with what [l] says of it. */
        fun learned(find: Find, l: Looked?): Find {
            if (l == null) return find.copy(looked = true)
            // What answers with a page instead of the file isn't that file (a link grown old).
            val mime = l.mime?.takeIf { it != "text/html" } ?: find.mime
            val s = l.stream
            return find.copy(
                size = if (l.ok && l.size > 0 && l.mime != "text/html") l.size else find.size,
                mime = mime,
                name = l.name ?: if (find.kind == PageMedia.Kind.STREAM) find.name else Types.typed(find.name, mime),
                seconds = find.seconds ?: s?.seconds,
                height = s?.heights?.firstOrNull() ?: find.height,
                locked = find.locked || s?.locked == true,
                live = s?.live == true,
                looked = true,
            )
        }
    }
}
