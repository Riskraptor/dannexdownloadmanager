package ke.co.kavangi.dannex.video

import android.content.Context
import android.os.Build
import ke.co.kavangi.dannex.BuildConfig
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.atomic.AtomicInteger

/** Where what reads the pages is on this phone, and which it is. */
class ToolHome(
    /** The app's programs: Android runs only those it installed itself. */
    val native: File,
    /** Where they are unpacked: DDM's own storage, left out of backups. */
    val root: File,
    val cache: File,
    /** Which engine and which reader this app carries: new ones are unpacked anew. */
    val engine: String,
    val reader: String,
    val sdk: Int,
    val included: Boolean,
    /** What is the same on every processor, in the app once ([Tools.READER], [Tools.ENGINE_SHARED]): by its name. */
    val shared: (String) -> InputStream = { throw FileNotFoundException(it) },
) {
    companion object {
        fun of(c: Context) = ToolHome(
            native = File(c.applicationInfo.nativeLibraryDir.orEmpty()),
            root = File(c.noBackupFilesDir, "video-tools"),
            cache = File(c.cacheDir, "video"),
            engine = BuildConfig.VIDEO_ENGINE,
            reader = BuildConfig.VIDEO_READER,
            sdk = Build.VERSION.SDK_INT,
            included = BuildConfig.VIDEO_TOOLS,
            shared = { c.assets.open("video/$it") },
        )
    }
}

/**
 * The part of DDM that reads video pages, on the phone: an engine and the reader it runs, carried
 * in the app and unpacked once for each version. Each look is a program of its own with its limits
 * ([Proc]); nothing stays running.
 */
class Tools(
    val home: ToolHome,
    private val start: suspend (command: List<String>, env: Map<String, String>, dir: File, limitMs: Long, most: Int) -> Ran = Proc::run,
) {
    /** The cookies a look was lent. */
    val cookies = CookieFiles(home.cache)

    /** Whether this phone can read pages itself. */
    enum class Able {
        YES,

        /** Android 6: what the reader runs on needs Android 7. */
        OLD_ANDROID,

        /** This build of the app carries none (or none for this processor). */
        NOT_INCLUDED,
    }

    val able: Able
        get() = when {
            !home.included || !File(home.native, ENGINE).exists() || !File(home.native, ENGINE_FILES).exists() -> Able.NOT_INCLUDED
            home.sdk < 24 -> Able.OLD_ANDROID
            else -> Able.YES
        }

    private val _unpacking = MutableStateFlow<Float?>(null)

    /** How far the first use's unpacking is (0 to 1); null when there is nothing to unpack. */
    val unpacking: StateFlow<Float?> = _unpacking.asStateFlow()

    private val lock = Mutex()
    private val engineDir get() = File(home.root, "engine-${home.engine}")
    fun readerDir(version: String) = File(home.root, "reader-$version")

    /** The reader used: a newer one fetched since ([ToolUpdates]), else the one the app came with. */
    val version: String
        get() {
            val fetched = runCatching { File(home.root, CURRENT).readText().trim() }.getOrNull()
            return if (fetched != null && newer(fetched, home.reader) && whole(readerDir(fetched))) fetched else home.reader
        }

    /** Whether the next look needs nothing unpacked. */
    val isReady: Boolean get() = whole(engineDir) && whole(readerDir(version))

    private fun whole(dir: File) = File(dir, MARK).exists()

    /** Unpacks what isn't yet; its progress in [unpacking]. [LookFailed] when it can't. */
    suspend fun ready() {
        when (able) {
            Able.YES -> Unit
            else -> throw LookFailed(Why.TOOLS)
        }
        if (isReady) return
        lock.withLock {
            if (isReady) return
            withContext(Dispatchers.IO) {
                try {
                    _unpacking.value = 0f
                    home.root.mkdirs()
                    if (home.root.usableSpace in 0 until ROOM) throw LookFailed(Why.ROOM)
                    val engine = listOf({ File(home.native, ENGINE_FILES).inputStream() }, { home.shared(ENGINE_SHARED) })
                    val reader = listOf({ home.shared(READER) })
                    fun size(zips: List<() -> InputStream>) = zips.sumOf { open -> open().use { it.available().toLong() } }
                    val first = size(engine)
                    val all = (first + size(reader)).coerceAtLeast(1).toFloat()
                    if (!whole(engineDir)) unpack(engine, engineDir) { _unpacking.value = (it / all).coerceAtMost(1f) }
                    if (!whole(readerDir(home.reader))) unpack(reader, readerDir(home.reader)) { _unpacking.value = ((first + it) / all).coerceAtMost(1f) }
                    sweep()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: IOException) {
                    throw LookFailed(if (e.message.orEmpty().contains("ENOSPC") || home.root.usableSpace < 5_000_000) Why.ROOM else Why.TOOLS)
                } finally {
                    _unpacking.value = null
                }
            }
        }
    }

    /** [zips] into [dir], which is there whole or not at all. */
    internal suspend fun unpack(zips: List<() -> InputStream>, dir: File, step: (Long) -> Unit = {}) = withContext(Dispatchers.IO) {
        val fresh = File(home.root, dir.name + ".new")
        remove(fresh)
        remove(dir)
        try {
            var read = 0L
            for (open in zips) {
                var here = 0L
                Unpack.zip(open(), fresh, MOST, {
                    here = it
                    step(read + it)
                }) { isActive }
                read += here
            }
            File(fresh, MARK).writeText("1")
            if (!fresh.renameTo(dir)) throw IOException("the folder took no name")
        } catch (e: Throwable) {
            remove(fresh)
            throw e
        }
    }

    /** What older versions of the app left. */
    private fun sweep() {
        val keep = setOf(engineDir.name, readerDir(home.reader).name, readerDir(version).name, CURRENT)
        home.root.listFiles()?.filter { it.name !in keep }?.forEach { remove(it) }
    }

    /** After a start that failed: everything unpacked anew the next time, and the app's own reader used. */
    suspend fun afresh() = lock.withLock {
        withContext(Dispatchers.IO) { home.root.listFiles()?.forEach { remove(it) } }
    }

    internal fun remove(f: File) {
        if (f.exists()) f.deleteRecursively()
    }

    /** Reader [version], unpacked and tried, is the one used from now on. */
    internal suspend fun use(version: String) = lock.withLock {
        withContext(Dispatchers.IO) {
            val tmp = File(home.root, "$CURRENT.new")
            tmp.writeText(version)
            val to = File(home.root, CURRENT)
            if (!tmp.renameTo(to)) {
                to.delete()
                tmp.renameTo(to)
            }
            if (running.get() == 0) sweep()
        }
    }

    /** Looks under way: what they read from isn't cleared away under them. */
    private val running = AtomicInteger()

    /** Runs the reader ([reader]: its version) with [args]. */
    suspend fun run(args: List<String>, limitMs: Long = Asks.LOOK_MS, most: Int = Asks.MAX_ANSWER, reader: String = version): Ran {
        home.cache.mkdirs()
        val command = listOf(File(home.native, ENGINE).path, "-s", readerDir(reader).path) + args
        running.incrementAndGet()
        return try {
            start(command, environment(), home.cache, limitMs, most)
        } catch (e: IOException) {
            // The phone didn't let it start.
            throw LookFailed(Why.TOOLS)
        } finally {
            running.decrementAndGet()
        }
    }

    /** The engine some sites' page code runs in. */
    val js: String get() = File(home.native, JS).path

    internal fun environment(): Map<String, String> {
        val usr = File(engineDir, "usr")
        return mapOf(
            "LD_LIBRARY_PATH" to File(usr, "lib").path,
            "PYTHONHOME" to usr.path,
            "PYTHONUTF8" to "1",
            "PYTHONIOENCODING" to "utf-8",
            "SSL_CERT_FILE" to File(usr, "etc/tls/cert.pem").path,
            "HOME" to home.cache.path,
            "TMPDIR" to home.cache.path,
            "XDG_CONFIG_HOME" to home.cache.path,
        )
    }

    companion object {
        const val ENGINE = "libddm_engine.so"
        const val ENGINE_FILES = "libddm_enginefiles.so"
        const val JS = "libddm_js.so"

        // In the app's assets, as packVideoTools packs them.
        const val ENGINE_SHARED = "engine.zip"
        const val READER = "reader.zip"
        internal const val MARK = ".whole"
        internal const val CURRENT = "current"

        /** Unpacked and once run, all of it takes about 60 MB. */
        private const val ROOM = 100L * 1024 * 1024
        private const val MOST = 200L * 1024 * 1024

        /** Whether reader [a] (`2026.12.12`, `2026.12.12.1`) is newer than [b]. */
        fun newer(a: String, b: String): Boolean {
            fun parts(v: String): List<Int>? = v.split('.').map { it.toIntOrNull() }.takeIf { null !in it }?.filterNotNull()
            val x = parts(a) ?: return false
            val y = parts(b) ?: return true
            for (i in 0 until maxOf(x.size, y.size)) {
                val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }
                if (d != 0) return d > 0
            }
            return false
        }
    }
}
