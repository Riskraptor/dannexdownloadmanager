package ke.co.kavangi.dannex.video

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/** What a program DDM ran said, and how it ended. */
class Ran(
    val code: Int,
    /** What it printed, at most as much as was allowed. */
    val out: ByteArray,
    /** The end of what it printed as errors. */
    val err: String,
    /** It printed more than allowed, and was stopped. */
    val tooMuch: Boolean = false,
    /** It took longer than allowed, and was stopped. */
    val tooLong: Boolean = false,
) {
    val ok get() = code == 0 && !tooMuch && !tooLong
}

/**
 * Runs a program with limits: its time, what it may print, and an end at once when what asked
 * for it goes away (the sheet closed, the download paused). Nothing it prints can fill the
 * phone's memory, and it never outlives its caller.
 */
object Proc {
    private const val ERR_MAX = 32 * 1024

    suspend fun run(command: List<String>, env: Map<String, String>, dir: File, limitMs: Long, maxOut: Int): Ran = withContext(Dispatchers.IO) {
        val process = ProcessBuilder(command).directory(dir).apply { environment().putAll(env) }.start()
        val out = ByteArrayOutputStream()
        val err = Tail(ERR_MAX)
        val full = AtomicBoolean(false)
        runCatching { process.outputStream.close() }
        val readOut = reader("ddm-video-out", process.inputStream) { b, n ->
            synchronized(out) {
                if (out.size() + n > maxOut) full.set(true) else out.write(b, 0, n)
            }
        }
        val readErr = reader("ddm-video-err", process.errorStream) { b, n -> err.add(b, n) }
        var late = false
        try {
            val end = System.nanoTime() + limitMs * 1_000_000
            var wait = 10L
            while (isActive && exit(process) == null) {
                if (full.get()) break
                if (System.nanoTime() > end) {
                    late = true
                    break
                }
                delay(wait)
                // Short waits at first (a program that fails ends at once), longer ones after.
                wait = (wait * 2).coerceAtMost(120)
            }
        } catch (e: CancellationException) {
            withContext(NonCancellable) { stop(process) }
            throw e
        }
        if (exit(process) == null) withContext(NonCancellable) { stop(process) }
        // What it still had to say (a child of its own may hold the pipe open: not waited for long).
        readOut.join(2_000)
        readErr.join(1_000)
        Ran(exit(process) ?: -1, synchronized(out) { out.toByteArray() }, err.text(), full.get(), late)
    }

    private fun exit(p: Process): Int? = try {
        p.exitValue()
    } catch (_: IllegalThreadStateException) {
        null
    }

    private suspend fun stop(p: Process) {
        p.destroy()
        repeat(20) {
            if (exit(p) != null) return
            delay(50)
        }
        kill(p)
    }

    /** Android 8 and later can end a program that doesn't listen; before it, destroy already does. */
    private fun kill(p: Process) {
        if (android.os.Build.VERSION.SDK_INT >= 26) runCatching { p.destroyForcibly() }
    }

    private fun reader(name: String, from: InputStream, take: (ByteArray, Int) -> Unit): Thread = thread(name = name, isDaemon = true) {
        val buf = ByteArray(16 * 1024)
        try {
            while (true) {
                val n = from.read(buf)
                if (n < 0) break
                take(buf, n)
            }
        } catch (_: IOException) {
            // The program ended with its pipe.
        }
    }

    /** The last [max] bytes of what is added. */
    private class Tail(private val max: Int) {
        private var kept = ByteArray(0)

        @Synchronized
        fun add(b: ByteArray, n: Int) {
            val all = kept + b.copyOf(n)
            kept = if (all.size > max) all.copyOfRange(all.size - max, all.size) else all
        }

        @Synchronized
        fun text(): String = String(kept, Charsets.UTF_8)
    }
}
