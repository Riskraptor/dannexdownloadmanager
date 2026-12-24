package ke.co.kavangi.dannex.browser

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

/** The shield's native side (android/tunnel, `shield_jni.rs`), in the tunnel's library. */
object ShieldNative {
    /** Whether the native library is in this APK and loaded on this phone. */
    val available: Boolean by lazy { runCatching { System.loadLibrary("ddm_tunnel") }.isSuccess }

    @JvmStatic external fun compile(paths: String, out: String): Int

    @JvmStatic external fun load(path: String): Boolean

    @JvmStatic external fun blocks(url: String, source: String, kind: String): Boolean

    @JvmStatic external fun hides(url: String, classes: String?, ids: String?): String?
}

/** What answers for the pages' requests: the native engine, or a test's own. */
interface ShieldEngine {
    val available: Boolean

    /** Compiles [lists] into [out]: how many rules, -1 when it couldn't. */
    fun compile(lists: List<File>, out: File): Int
    fun load(engine: File): Boolean
    fun blocks(url: String, source: String, kind: String): Boolean

    /** What to hide in page [url]; with [classes] and [ids] (one a line), because of them. One selector a line. */
    fun hides(url: String, classes: String? = null, ids: String? = null): String?

    object Native : ShieldEngine {
        override val available get() = ShieldNative.available
        override fun compile(lists: List<File>, out: File) = ShieldNative.compile(lists.joinToString("\n") { it.path }, out.path)
        override fun load(engine: File) = ShieldNative.load(engine.path)
        override fun blocks(url: String, source: String, kind: String) = ShieldNative.blocks(url, source, kind)
        override fun hides(url: String, classes: String?, ids: String?) = ShieldNative.hides(url, classes, ids)
    }
}

/** A block list the phone fetches from those who make it. */
data class ShieldList(val file: String, val title: String, val url: String)

/**
 * The shield: EasyList and EasyPrivacy, fetched from their publisher, compiled once on the phone
 * and kept; brought up to date every few days on a network that isn't metered. It only says what
 * is an ad or a tracker: what is done about it is the pages' side ([PageClient]).
 */
class Shield(
    private val dir: File,
    private val client: () -> OkHttpClient,
    private val scope: CoroutineScope,
    private val engine: ShieldEngine = ShieldEngine.Native,
    private val lists: List<ShieldList> = LISTS,
    private val clock: () -> Long = System::currentTimeMillis,
    private val onUpdated: suspend (Long) -> Unit = {},
) {
    constructor(context: Context, client: () -> OkHttpClient, scope: CoroutineScope, onUpdated: suspend (Long) -> Unit) :
        this(File(context.filesDir, "browser/shield"), client, scope, onUpdated = onUpdated)

    enum class State {
        /** This build has no native library: there is no shield. */
        ABSENT,

        /** Its lists aren't here yet. */
        EMPTY,
        FETCHING,

        /** The lists couldn't be fetched, and there are none of before. */
        FAILED,
        UP,
    }

    private val _state = MutableStateFlow(State.EMPTY)
    val state: StateFlow<State> = _state
    private val one = Mutex()

    @Volatile
    private var up = false

    private val compiled get() = File(dir, "engine.dat")
    private fun file(l: ShieldList) = File(dir, l.file)

    /** Takes up the engine of before, then looks for newer lists when they are due and [unmetered]. */
    fun start(unmetered: () -> Boolean) {
        scope.launch(Dispatchers.IO) {
            one.withLock { open() }
            if (!engine.available) return@launch
            // The first time they are fetched on any network (about as much as one web page's
            // pictures): until then there is no shield at all.
            if (!up || (due() && unmetered())) update()
        }
    }

    private fun open() {
        if (up) return
        if (!engine.available) {
            _state.value = State.ABSENT
            return
        }
        if (compiled.exists() && runCatching { engine.load(compiled) }.getOrDefault(false)) return raised()
        // The engine is missing, or another version of Dannex made it: made again from the lists.
        val kept = lists.map(::file).filter { it.length() > 0 }
        if (kept.isNotEmpty() && build(kept)) raised()
    }

    private fun raised() {
        up = true
        _state.value = State.UP
    }

    private fun build(from: List<File>): Boolean = runCatching { engine.compile(from, compiled) > 0 && engine.load(compiled) }.getOrDefault(false)

    /** By the oldest of them: one that couldn't be fetched the last time is asked for again. */
    private fun due(): Boolean = clock() - (lists.minOfOrNull { file(it).lastModified() } ?: 0) > EVERY_MS

    /** Fetches the lists now; true when the shield is up with them. */
    suspend fun update(): Boolean = withContext(Dispatchers.IO) {
        one.withLock {
            if (!engine.available) return@withLock false
            if (!up) _state.value = State.FETCHING
            val fresh = lists.map { l -> fetch(l) }
            if (fresh.all { it } && build(lists.map(::file))) {
                raised()
                onUpdated(clock())
                true
            } else {
                _state.value = if (up) State.UP else State.FAILED
                false
            }
        }
    }

    /** One list, written whole beside the old one and put in its place; asked as nobody in particular. */
    private fun fetch(l: ShieldList): Boolean = runCatching {
        dir.mkdirs()
        val old = file(l)
        val request = Request.Builder().url(l.url).header("User-Agent", "Dannex").build()
        client().newBuilder().callTimeout(3, TimeUnit.MINUTES).build().newCall(request).execute().use { r ->
            if (!r.isSuccessful) throw IOException("${r.code}")
            val next = File(dir, l.file + ".new")
            var size = 0L
            next.outputStream().use { out ->
                val buffer = ByteArray(64 * 1024)
                val input = r.body.byteStream()
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    size += n
                    if (size > MAX_LIST) throw IOException("too large")
                    out.write(buffer, 0, n)
                }
            }
            // A sign-in page of a hotel's network isn't a list.
            val head = next.bufferedReader().use { it.readLine().orEmpty() }
            if (!head.startsWith("[Adblock") && !head.startsWith("!")) {
                next.delete()
                throw IOException("not a list")
            }
            old.delete()
            if (!next.renameTo(old)) throw IOException("not kept")
            old.setLastModified(clock())
        }
        true
    }.getOrDefault(false)

    /** Whether page [source]'s request for [url] is an ad's or a tracker's. False while there is no engine. */
    fun blocks(url: String, source: String, kind: String): Boolean =
        up && kind != "main_frame" && runCatching { engine.blocks(url, source, kind) }.getOrDefault(false)

    fun hides(url: String, classes: String? = null, ids: String? = null): String? = if (up) runCatching { engine.hides(url, classes, ids) }.getOrNull() else null

    companion object {
        val LISTS = listOf(
            ShieldList("easylist.txt", "EasyList", "https://easylist.to/easylist/easylist.txt"),
            ShieldList("easyprivacy.txt", "EasyPrivacy", "https://easylist.to/easylist/easyprivacy.txt"),
        )
        private val EVERY_MS = TimeUnit.DAYS.toMillis(4)
        private const val MAX_LIST = 32L * 1024 * 1024
    }
}
