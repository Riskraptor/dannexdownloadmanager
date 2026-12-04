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
import ke.co.kavangi.dannex.remote.uploadStatus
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
import ke.co.kavangi.dannex.remote.Link
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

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
    /** A file began to go to its computer (once a send, when the computer took it up): its
     *  notification ("Sending to …"), which [onDone]'s replaces when it lands. */
    private val onStarted: (UploadEntity, String) -> Unit = { _, _ -> },
) {
    val items: StateFlow<List<UploadEntity>> = dao.observe().stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val _live = MutableStateFlow<Map<Long, Live>>(emptyMap())
    val live: StateFlow<Map<Long, Live>> = _live.asStateFlow()

    private val jobs = ConcurrentHashMap<Long, Job>()
    private val failures = ConcurrentHashMap<Long, Int>()
    /** A send that failed (its computer out of reach) isn't tried again before this time: the
     *  wait grows (Backoff), and the row stays still on "Waiting to go to …" meanwhile. */
    private val notBefore = ConcurrentHashMap<Long, Long>()
    /** Being paused or cancelled: the queue leaves it alone, so the send just stopped isn't
     *  started again before its row says so (or is gone). */
    private val stopping: MutableSet<Long> = java.util.Collections.newSetFromMap(ConcurrentHashMap())
    private val poke = Channel<Unit>(Channel.CONFLATED)

    /** The sends already announced as going (one notification when it goes, one when it lands). */
    private val announced: MutableSet<Long> = java.util.Collections.newSetFromMap(ConcurrentHashMap())

    init {
        scope.launch(Dispatchers.IO) {
            dao.requeueRunning()
            for (u in poke) schedule()
        }
        // A computer back in reach: what waits for it goes at once, its wait cut short.
        scope.launch(Dispatchers.IO) {
            computers().states
                .map { all -> all.filterValues { it.link == Link.CONNECTED }.keys }
                .distinctUntilChanged()
                .collect { reached ->
                    val waiting = items.value.filter { it.computerId in reached && notBefore.remove(it.id) != null }
                    if (waiting.isNotEmpty()) poke()
                }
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
        val now = System.currentTimeMillis()
        for (u in dao.runnable()) {
            if (jobs.containsKey(u.id) || u.id in stopping || u.computerId in busyComputers || (notBefore[u.id] ?: 0) > now) continue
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
                        dao.update(done)
                        if (done.copy) runCatching { Uri.parse(done.uri).path?.let { File(it).delete() } }
                        failures.remove(u.id)
                        notBefore.remove(u.id)
                        onDone(done, computers().list.value.firstOrNull { it.caSha256 == done.computerId }?.name ?: "")
                    }
                    Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.OTHER -> {
                        val f = (failures[u.id] ?: 0) + 1
                        failures[u.id] = f
                        // Not again before its wait is over (the poke below, and every other one
                        // meanwhile, skips it), unless the computer comes back first.
                        notBefore[u.id] = System.currentTimeMillis() + Backoff.after(f)
                        dao.update(u.copy(state = DownloadState.QUEUED, error = outcome.name))
                        scope.launch {
                            delay(Backoff.after(f))
                            poke()
                        }
                    }
                    // No room on the computer keeps how much is needed and free, for the row to say.
                    else -> dao.update(
                        u.copy(state = DownloadState.ERROR, error = u.error?.takeIf { outcome == Failure.NO_SPACE && it.startsWith("NO_SPACE:") } ?: outcome.name),
                    )
                }
            } finally {
                jobs.remove(first.id)
                _live.update { it - first.id }
                poke()
            }
        }
    }

    /**
     * Send [start]: posted (again: the computer takes up a file it already has part of), then
     * only the parts it lacks, in [PIECE]s. Null when complete, else why it stopped.
     */
    private suspend fun run(start: UploadEntity, saved: (UploadEntity) -> Unit): Failure? {
        val c = computers()
        val t = c.target(start.computerId) ?: return Failure.NOT_PAIRED
        var u = start
        val status = when (val r = c.client.uploadStart(t, u.name, u.size, u.mime)) {
            is RemoteResult.Ok -> r.value
            is RemoteResult.Err -> {
                // Not enough room there: how much is needed and free, for the row to say.
                u = u.copy(error = r.code?.takeIf { it.startsWith("no-space:") }?.let { "NO_SPACE:" + it.removePrefix("no-space:") })
                if (u.error != null) {
                    dao.update(u)
                    saved(u)
                }
                return r.failure
            }
        }
        if (u.remoteId != status.id) {
            u = u.copy(remoteId = status.id)
            dao.update(u)
            saved(u)
        }
        if (!status.complete && announced.add(u.id)) {
            onStarted(u, c.list.value.firstOrNull { it.caSha256 == u.computerId }?.name ?: "")
        }
        if (status.complete) {
            u = u.copy(savedIn = status.savedIn ?: u.savedIn)
            saved(u)
            return null
        }
        val total = if (u.size >= 0) u.size else status.size
        val missing = status.missing()
        val haveBytes = total - missing.sumOf { it.last - it.first + 1 }
        val input = runCatching { context.contentResolver.openInputStream(Uri.parse(u.uri)) }.getOrNull() ?: return Failure.OTHER
        input.use { stream ->
            var at = 0L
            val sent = AtomicLong(haveBytes)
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
                for (gap in missing) {
                    // The file is read once, forwards: skip what the computer already has.
                    while (at < gap.first) {
                        val n = stream.skip(gap.first - at)
                        if (n <= 0) return Failure.OTHER
                        at += n
                    }
                    var from = gap.first
                    while (from <= gap.last) {
                        val length = minOf(PIECE, gap.last - from + 1)
                        val r = c.client.uploadPiece(c.target(u.computerId) ?: t, status.id, from, length, total, stream) { n -> sent.addAndGet(n) }
                        at = from + length
                        if (r is RemoteResult.Err) {
                            u = u.copy(sent = sent.get())
                            dao.update(u)
                            saved(u)
                            return r.failure
                        }
                        from += length
                        val answer = (r as RemoteResult.Ok).value
                        u = u.copy(sent = sent.get(), savedIn = answer?.savedIn ?: u.savedIn)
                        dao.update(u)
                        saved(u)
                        if (answer?.complete == true) return null
                    }
                }
            } finally {
                meter.cancel()
            }
        }
        // Every part sent: the computer says whether it is whole (a part cut short is sent again next time).
        return when (val r = c.client.uploadStatus(c.target(u.computerId) ?: t, status.id)) {
            is RemoteResult.Ok -> if (r.value.complete) {
                u = u.copy(savedIn = r.value.savedIn ?: u.savedIn)
                saved(u)
                null
            } else {
                Failure.OTHER
            }
            is RemoteResult.Err -> r.failure
        }
    }

    fun pause(id: Long) = scope.launch(Dispatchers.IO) {
        stopping += id
        try {
            dao.setState(id, DownloadState.PAUSED)
            jobs.remove(id)?.let {
                it.cancel()
                it.join()
            }
            dao.setState(id, DownloadState.PAUSED)
            notBefore.remove(id)
        } finally {
            stopping -= id
        }
    }

    fun resume(id: Long) = scope.launch(Dispatchers.IO) {
        stopping -= id
        notBefore.remove(id)
        failures.remove(id)
        dao.setState(id, DownloadState.QUEUED)
        failures.remove(id)
        poke()
        keepAlive()
    }

    /** Stop sending [id]: off the list at once (the send stopped, never started again), its copy
     *  deleted; the computer told to drop what it had of it when it can be reached, meanwhile
     *  (it drops an unfinished one by itself after a while). */
    fun cancel(id: Long) = scope.launch(Dispatchers.IO) {
        stopping += id
        val u = dao.get(id)
        dao.delete(id)
        jobs.remove(id)?.let {
            it.cancel()
            it.join()
        }
        failures.remove(id)
        notBefore.remove(id)
        _live.update { it - id }
        if (u == null) return@launch
        if (u.copy) runCatching { Uri.parse(u.uri).path?.let { File(it).delete() } }
        if (u.remoteId != null && u.state != DownloadState.DONE) {
            val c = computers()
            c.target(u.computerId)?.let { c.client.uploadCancel(it, u.remoteId) }
        }
    }

    fun clearFinished() = scope.launch(Dispatchers.IO) { dao.clearFinished() }

    /**
     * Send [id] to [computer] instead: stopped where it is, sent again from the start to the new
     * computer (the old one told to drop what it had of it). A finished send stays as it is.
     */
    fun retarget(id: Long, computer: String) = scope.launch(Dispatchers.IO) {
        stopping += id
        val old: UploadEntity?
        try {
            old = dao.get(id)
            if (old == null || old.computerId == computer || old.state == DownloadState.DONE) return@launch
            jobs.remove(id)?.let {
                it.cancel()
                it.join()
            }
            failures.remove(id)
            notBefore.remove(id)
            announced.remove(id)
            _live.update { it - id }
            dao.update(old.copy(computerId = computer, remoteId = null, sent = 0, state = DownloadState.QUEUED, error = null, savedIn = null))
        } finally {
            stopping -= id
        }
        poke()
        keepAlive()
        if (old.remoteId != null) {
            val c = computers()
            c.target(old.computerId)?.let { c.client.uploadCancel(it, old.remoteId) }
        }
    }

    companion object {
        /** A piece sent in one request: small enough to lose little when the network drops. */
        const val PIECE = 4L shl 20
    }
}
