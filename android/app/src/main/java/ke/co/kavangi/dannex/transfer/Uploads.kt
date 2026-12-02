package ke.co.kavangi.dannex.transfer

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadDao
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.uploadCancel
import ke.co.kavangi.dannex.remote.uploadHave
import ke.co.kavangi.dannex.remote.uploadPiece
import ke.co.kavangi.dannex.remote.uploadStart
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/**
 * Files this phone sends to its computers: one at a time per computer, in pieces the computer
 * acknowledges, so a dropped network, a closed app or a restarted phone goes on from what the
 * computer already has. Kept running in the background with the downloads.
 */
class Uploads(
    private val context: Context,
    private val dao: UploadDao,
    private val computers: () -> Computers,
    private val keepAlive: () -> Unit,
    private val onDone: (UploadEntity, String) -> Unit,
    private val scope: CoroutineScope,
) {
    val items: StateFlow<List<UploadEntity>> = dao.observe().stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val _live = MutableStateFlow<Map<Long, Live>>(emptyMap())
    val live: StateFlow<Map<Long, Live>> = _live.asStateFlow()

    private val jobs = ConcurrentHashMap<Long, Job>()
    private val failures = ConcurrentHashMap<Long, Int>()
    private val poke = Channel<Unit>(Channel.CONFLATED)

    init {
        scope.launch(Dispatchers.IO) {
            dao.requeueRunning()
            for (u in poke) schedule()
        }
    }

    fun poke() {
        poke.trySend(Unit)
    }

    fun busy() = jobs.isNotEmpty() || items.value.any { it.state == DownloadState.QUEUED }

    /**
     * Send [uris] to computer [computer]. A file shared by another app may not stay readable
     * (its permission ends with the share): such a file is copied into the app's own cache
     * first, and the copy deleted once sent.
     */
    suspend fun send(computer: String, uris: List<Uri>, fromShare: Boolean): Int {
        var n = 0
        for (uri in uris) {
            val (name, size) = describe(uri)
            var source = uri
            var copy = false
            val kept = runCatching {
                context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }.isSuccess
            if (fromShare && !kept && uri.scheme == "content") {
                val dir = File(context.cacheDir, "uploads").apply { mkdirs() }
                val f = File(dir, "${System.nanoTime()}-${Naming.sanitize(name)}")
                val ok = runCatching {
                    context.contentResolver.openInputStream(uri)?.use { i -> f.outputStream().use { o -> i.copyTo(o, 1 shl 16) } }
                }.isSuccess
                if (!ok || !f.exists()) continue
                source = Uri.fromFile(f)
                copy = true
            }
            dao.insert(
                UploadEntity(
                    computerId = computer, uri = source.toString(), name = Naming.sanitize(name),
                    size = if (size > 0) size else if (copy) File(source.path!!).length() else -1,
                    mime = context.contentResolver.getType(uri) ?: MediaKinds.mimeOf(name), copy = copy,
                ),
            )
            n++
        }
        poke()
        keepAlive()
        return n
    }

    private fun describe(uri: Uri): Pair<String, Long> {
        if (uri.scheme == "file") return (uri.lastPathSegment ?: "file") to (uri.path?.let { File(it).length() } ?: -1)
        runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val name = c.getString(0) ?: uri.lastPathSegment ?: "file"
                    val size = if (c.isNull(1)) -1 else c.getLong(1)
                    return name to size
                }
            }
        }
        return (uri.lastPathSegment?.substringAfterLast('/') ?: "file") to -1L
    }

    private suspend fun schedule() {
        val busyComputers = jobs.keys.mapNotNull { id -> items.value.firstOrNull { it.id == id }?.computerId }.toSet()
        for (u in dao.runnable()) {
            if (jobs.containsKey(u.id) || u.computerId in busyComputers) continue
            start(u)
            break
        }
    }

    private fun start(first: UploadEntity) {
        jobs[first.id] = scope.launch(Dispatchers.IO) {
            var u = first
            try {
                dao.setState(u.id, DownloadState.RUNNING)
                val outcome = run(u) { updated -> u = updated }
                when (outcome) {
                    null -> {
                        val done = u.copy(state = DownloadState.DONE, sent = u.size, finishedAt = System.currentTimeMillis(), error = null)
                        dao.upsert(done)
                        if (done.copy) runCatching { Uri.parse(done.uri).path?.let { File(it).delete() } }
                        failures.remove(u.id)
                        onDone(done, computers().list.value.firstOrNull { it.caSha256 == done.computerId }?.name ?: "")
                    }
                    Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.OTHER -> {
                        val f = (failures[u.id] ?: 0) + 1
                        failures[u.id] = f
                        dao.upsert(u.copy(state = DownloadState.QUEUED, error = outcome.name))
                        scope.launch {
                            delay(Backoff.after(f))
                            poke()
                        }
                    }
                    else -> dao.upsert(u.copy(state = DownloadState.ERROR, error = outcome.name))
                }
            } finally {
                jobs.remove(first.id)
                _live.update { it - first.id }
                poke()
            }
        }
    }

    /** Send [u]; null when complete, else why it stopped. */
    private suspend fun run(start: UploadEntity, saved: (UploadEntity) -> Unit): Failure? {
        val c = computers()
        val t = c.target(start.computerId) ?: return Failure.NOT_PAIRED
        var u = start
        val remote = u.remoteId ?: when (val r = c.client.uploadStart(t, u.name, u.size, u.mime)) {
            is RemoteResult.Ok -> r.value
            is RemoteResult.Err -> return r.failure
        }
        if (u.remoteId == null) {
            u = u.copy(remoteId = remote)
            dao.upsert(u)
            saved(u)
        }
        val have = when (val r = c.client.uploadHave(t, remote)) {
            is RemoteResult.Ok -> r.value
            is RemoteResult.Err -> if (r.failure == Failure.NOT_SUPPORTED) 0L else return r.failure
        }
        val total = u.size
        val input = runCatching { context.contentResolver.openInputStream(Uri.parse(u.uri)) }.getOrNull() ?: return Failure.OTHER
        input.use { stream ->
            var at = 0L
            while (at < have) at += stream.skip(have - at).takeIf { it > 0 } ?: break
            val sent = AtomicLong(have)
            val meter = scope.launch {
                var last = sent.get()
                var lastAt = System.nanoTime()
                var speed = 0.0
                while (isActive) {
                    delay(500)
                    val now = System.nanoTime()
                    val s = sent.get()
                    val inst = (s - last) * 1e9 / (now - lastAt).coerceAtLeast(1)
                    speed = if (speed == 0.0) inst else speed * 0.6 + inst * 0.4
                    last = s
                    lastAt = now
                    _live.update { it + (u.id to Live(s, total, speed.toLong(), 1)) }
                }
            }
            try {
                var from = have
                while (total < 0 || from < total) {
                    val length = if (total < 0) PIECE else minOf(PIECE, total - from)
                    if (length <= 0) break
                    val r = c.client.uploadPiece(c.target(u.computerId) ?: t, remote, from, length, total, stream) { n -> sent.addAndGet(n) }
                    if (r is RemoteResult.Err) {
                        u = u.copy(sent = from)
                        dao.upsert(u)
                        saved(u)
                        return r.failure
                    }
                    from += length
                    u = u.copy(sent = from, savedIn = (r as RemoteResult.Ok).value ?: u.savedIn)
                    dao.upsert(u)
                    saved(u)
                }
            } finally {
                meter.cancel()
            }
        }
        return null
    }

    fun pause(id: Long) = scope.launch(Dispatchers.IO) {
        jobs.remove(id)?.let {
            it.cancel()
            it.join()
        }
        dao.setState(id, DownloadState.PAUSED)
    }

    fun resume(id: Long) = scope.launch(Dispatchers.IO) {
        dao.setState(id, DownloadState.QUEUED)
        failures.remove(id)
        poke()
        keepAlive()
    }

    /** Stop sending [id]; the computer drops what it had of it. */
    fun cancel(id: Long) = scope.launch(Dispatchers.IO) {
        jobs.remove(id)?.let {
            it.cancel()
            it.join()
        }
        val u = dao.get(id) ?: return@launch
        val c = computers()
        if (u.remoteId != null && u.state != DownloadState.DONE) c.target(u.computerId)?.let { c.client.uploadCancel(it, u.remoteId) }
        if (u.copy) runCatching { Uri.parse(u.uri).path?.let { File(it).delete() } }
        dao.delete(id)
    }

    fun clearFinished() = scope.launch(Dispatchers.IO) { dao.clearFinished() }

    companion object {
        /** A piece sent in one request: small enough to lose little when the network drops. */
        const val PIECE = 4L shl 20
    }
}
