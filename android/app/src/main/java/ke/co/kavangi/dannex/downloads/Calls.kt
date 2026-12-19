package ke.co.kavangi.dannex.downloads

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import okhttp3.Call
import okhttp3.Response
import okhttp3.ResponseBody
import okio.BufferedSource
import okio.ForwardingSource
import okio.buffer
import java.io.IOException
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap

/**
 * Requests that end the moment what asked for them is stopped (a download paused, a sheet
 * closed): a read that waits for a slow server would otherwise be waited for, a minute at worst.
 */
class Calls {
    private val open = Collections.newSetFromMap(ConcurrentHashMap<Call, Boolean>())

    @Volatile
    private var stopped = false

    /** [call]'s answer: [during] can end it until its body is closed. */
    fun answer(call: Call): Response {
        open += call
        if (stopped) call.cancel()
        return try {
            val res = call.execute()
            res.newBuilder().body(Watched(res.body) { open -= call }).build()
        } catch (e: IOException) {
            open -= call
            throw e
        }
    }

    private class Watched(private val body: ResponseBody, private val closed: () -> Unit) : ResponseBody() {
        private val watched: BufferedSource = object : ForwardingSource(body.source()) {
            override fun close() {
                closed()
                super.close()
            }
        }.buffer()

        override fun contentType() = body.contentType()
        override fun contentLength() = body.contentLength()
        override fun source() = watched
    }

    /** Runs [block]; when it is cancelled, so are the requests it started. */
    suspend fun <T> during(block: suspend CoroutineScope.() -> T): T = coroutineScope {
        stopped = false
        val watch = launch(Dispatchers.IO, CoroutineStart.UNDISPATCHED) {
            try {
                awaitCancellation()
            } finally {
                stopped = true
                open.toList().forEach { it.cancel() }
            }
        }
        try {
            block()
        } finally {
            watch.cancel()
        }
    }
}
