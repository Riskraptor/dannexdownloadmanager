package ke.co.kavangi.dannex.transfer

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.documentfile.provider.DocumentFile
import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadDao
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.UploadAnswer
import ke.co.kavangi.dannex.remote.uploadCancel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/** A file to send: where it is read from, and the folder it is in when a folder is sent as one
 *  (relative, starting with the folder's name: `Trip/Day 1`). */
data class Outgoing(val uri: Uri, val folder: String? = null)

/**
 * Files this phone sends to its computers: one at a time per computer, in pieces the computer
 * acknowledges, so a dropped network, a closed app or a restarted phone goes on from what the
 * computer already has. Kept running in the background with the downloads. What happens is
 * always said: waiting for the computer, waiting for its person to say yes (then going at once),
 * they said no (the file kept here), damaged on the way (sent again once), "3 of 12" for files
 * sent together. The way of one send is [SendFlow]'s.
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
    /** A send stopped for its computer's person: asked to say yes ([Failure.WAITING_FOR_OK], once),
     *  they said no ([Failure.SAID_NO]), or it came damaged twice ([Failure.DAMAGED]). */
    private val onStopped: (UploadEntity, String, Failure) -> Unit = { _, _, _ -> },
) {
    val items: StateFlow<List<UploadEntity>> = dao.observe().stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val _live = MutableStateFlow<Map<Long, Live>>(emptyMap())
    val live: StateFlow<Map<Long, Live>> = _live.asStateFlow()

    /** Sends whose checksum is being read before they go: how far (0 to 1). */
    private val _checking = MutableStateFlow<Map<Long, Float>>(emptyMap())
    val checking: StateFlow<Map<Long, Float>> = _checking.asStateFlow()

    private val jobs = ConcurrentHashMap<Long, Job>()
    private val failures = ConcurrentHashMap<Long, Int>()
    /** Times each send was answered "waiting for a yes": its next ask a little later each time. */
    private val asks = ConcurrentHashMap<Long, Int>()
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
                    waiting.forEach { failures.remove(it.id) }
                    if (waiting.isNotEmpty()) poke()
                }
        }
        // The person at a computer answered about a file: it goes at once, or says no.
        scope.launch(Dispatchers.IO) {
            computers().uploadAnswers.collect { (computer, answer) -> answered(computer, answer) }
        }
    }

    fun poke() {
        poke.trySend(Unit)
    }

    /** Whether a send runs, or will in a moment: worth keeping the app running for. */
    fun busy() = (jobs.keys + items.value.filter { it.state == DownloadState.QUEUED }.map { it.id })
        .any { worthStaying(failures[it] ?: 0, asks[it] ?: 0) }

    /** Everything waiting its turn after failures tries again now (the quarter-hourly look with the app closed). */
    fun tryAgain() {
        failures.clear()
        asks.clear()
        notBefore.clear()
        poke()
    }

    /**
     * Send [uris] to computer [computer]: several at once go as one batch (the computer shows
     * "3 of 12"); a folder (a document tree, as the folder picker gives it) goes as a folder.
     */
    suspend fun send(computer: String, uris: List<Uri>, fromShare: Boolean): Int =
        sendAll(computer, uris.flatMap { if (isTree(it)) folderFiles(it) else listOf(Outgoing(it)) }, fromShare)

    /**
     * Send the folder [tree] (a document tree, as Android's folder picker gives it, readable for
     * good) to [computer] as a folder: each file with the folder it is in, starting with the
     * folder's own name, kept so on the computer; all of them one batch.
     */
    suspend fun sendFolder(computer: String, tree: Uri): Int {
        runCatching { context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        return sendAll(computer, folderFiles(tree), fromShare = false)
    }

    /**
     * Send [files] to [computer]. A file shared by another app may not stay readable (its
     * permission ends with the share): such a file is copied into the app's own cache first (its
     * checksum taken on the way), and the copy deleted once sent.
     */
    suspend fun sendAll(computer: String, files: List<Outgoing>, fromShare: Boolean): Int {
        val batch = if (files.size > 1) newBatch() else null
        var n = 0
        for (item in files) {
            val uri = item.uri
            val (name, size) = describe(uri)
            var source = uri
            var copy = false
            var sha256: String? = null
            val kept = runCatching {
                context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }.isSuccess
            if (fromShare && !kept && uri.scheme == "content") {
                val dir = File(context.cacheDir, "uploads").apply { mkdirs() }
                val f = File(dir, "${System.nanoTime()}-${Naming.clamp(Naming.sanitize(name), 100, 200)}")
                sha256 = runCatching {
                    context.contentResolver.openInputStream(uri)?.use { i -> Checksums.copy(i, f.outputStream()) }
                }.getOrNull()
                if (sha256 == null || !f.exists()) {
                    f.delete()
                    continue
                }
                source = Uri.fromFile(f)
                copy = true
            }
            dao.insert(
                UploadEntity(
                    computerId = computer, uri = source.toString(), name = Naming.sanitize(name),
                    size = if (size > 0) size else if (copy) File(source.path!!).length() else -1,
                    mime = context.contentResolver.getType(uri) ?: MediaKinds.mimeOf(name), copy = copy,
                    sha256 = sha256, folder = item.folder, batch = batch, batchFiles = if (batch != null) files.size else 0,
                ),
            )
            n++
        }
        // Some couldn't be read: the batch is as many as went.
        if (batch != null && n in 1 until files.size) dao.setBatchFiles(batch, n)
        poke()
        keepAlive()
        return n
    }

    /** A document tree (`content://…/tree/<id>`): a folder the folder picker gave. */
    private fun isTree(uri: Uri) = uri.scheme == "content" && uri.pathSegments.size == 2 && uri.pathSegments[0] == "tree"

    /** Every file under the folder [tree], with the folder it is in (starting with the folder's name). */
    private fun folderFiles(tree: Uri): List<Outgoing> {
        val root = DocumentFile.fromTreeUri(context, tree) ?: return emptyList()
        val out = mutableListOf<Outgoing>()
        fun walk(d: DocumentFile, path: String) {
            for (f in d.listFiles()) {
                val name = f.name ?: continue
                if (f.isDirectory) walk(f, "$path/${Naming.sanitize(name)}") else out += Outgoing(f.uri, path)
            }
        }
        walk(root, Naming.sanitize(root.name ?: "Folder"))
        return out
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

    private fun nameOf(computer: String) = computers().list.value.firstOrNull { it.caSha256 == computer }?.name ?: ""

    private fun start(first: UploadEntity) {
        jobs[first.id] = scope.launch(Dispatchers.IO) {
            var u = first
            try {
                // Waiting for a yes (or given one) is still said while it asks again.
                dao.setState(u.id, DownloadState.RUNNING, u.error?.takeIf { it == SendFlow.WAITING_FOR_OK || it == SendFlow.SAID_YES })
                val outcome = run(u) { updated -> u = updated }
                when (outcome) {
                    null -> {
                        val done = u.copy(state = DownloadState.DONE, sent = u.size, finishedAt = System.currentTimeMillis(), error = null)
                        dao.update(done)
                        if (done.copy) runCatching { Uri.parse(done.uri).path?.let { File(it).delete() } }
                        failures.remove(u.id)
                        asks.remove(u.id)
                        notBefore.remove(u.id)
                        onDone(done, nameOf(done.computerId))
                    }
                    // The person at the computer is asked: asked again a little later each time
                    // (at once when their answer is heard), never counted as a failure.
                    Failure.WAITING_FOR_OK -> {
                        val n = (asks[u.id] ?: 0) + 1
                        asks[u.id] = n
                        val wait = askWait(n)
                        notBefore[u.id] = System.currentTimeMillis() + wait
                        dao.update(u.copy(state = DownloadState.QUEUED, error = SendFlow.WAITING_FOR_OK))
                        if (n == 1) onStopped(u, nameOf(u.computerId), outcome)
                        scope.launch {
                            delay(wait)
                            poke()
                        }
                    }
                    // They said no, or it came damaged twice: it stops, the file kept on the phone.
                    Failure.SAID_NO, Failure.DAMAGED -> {
                        asks.remove(u.id)
                        dao.update(u.copy(state = DownloadState.ERROR, error = outcome.name))
                        onStopped(u, nameOf(u.computerId), outcome)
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
                _checking.update { it - first.id }
                poke()
            }
        }
    }

    /** Send [start] ([SendFlow]), its speed and its checksum's progress shown as it goes. */
    private suspend fun run(start: UploadEntity, saved: (UploadEntity) -> Unit): Failure? {
        val c = computers()
        if (c.target(start.computerId) == null) return Failure.NOT_PAIRED
        var u = start
        val flow = SendFlow(
            c.client,
            target = { c.target(start.computerId) },
            open = { context.contentResolver.openInputStream(Uri.parse(it.uri)) },
            save = { updated ->
                u = updated
                dao.update(updated)
                saved(updated)
            },
            started = {
                failures.remove(it.id)
                if (announced.add(it.id)) onStarted(it, nameOf(it.computerId))
            },
        )
        val meter = scope.launch {
            var last = -1L
            var lastAt = System.nanoTime()
            var speed = 0.0
            while (isActive) {
                delay(500)
                val checked = flow.checked.get()
                if (checked >= 0) {
                    _checking.update { it + (start.id to if (u.size > 0) checked.toFloat() / u.size else 0f) }
                    continue
                }
                _checking.update { it - start.id }
                val now = System.nanoTime()
                val s = flow.sent.get()
                if (s < 0) continue
                if (last < 0 || s < last) {
                    // Started, or sent again from the start: no speed from before.
                    last = s
                    lastAt = now
                    speed = 0.0
                }
                val inst = (s - last) * 1e9 / (now - lastAt).coerceAtLeast(1)
                speed = if (speed == 0.0) inst else speed * 0.6 + inst * 0.4
                last = s
                lastAt = now
                _live.update { it + (start.id to Live(s, u.size, speed.toLong(), 1)) }
            }
        }
        return try {
            flow.run(start)
        } finally {
            meter.cancel()
        }
    }

    /**
     * The person at computer [computer] answered about a file (`event: upload-answer`): matched by
     * its name and size among the sends waiting for a yes there (by its size alone when the
     * computer cleaned its name). Yes: it goes at once (after the file going there now, if one
     * is); no: it stops and says so. A send asking right now hears the answer itself.
     */
    suspend fun answered(computer: String, answer: UploadAnswer) {
        val waiting = dao.runnable().filter { it.computerId == computer && !jobs.containsKey(it.id) }
        val match = answeredSends(waiting, answer)
        if (match.isEmpty()) {
            // Not told apart: each one waiting for a yes asks again now.
            waiting.filter { it.error == SendFlow.WAITING_FOR_OK }.forEach { notBefore.remove(it.id) }
        }
        for (u in match) {
            asks.remove(u.id)
            notBefore.remove(u.id)
            if (answer.ok) {
                dao.setState(u.id, DownloadState.QUEUED, SendFlow.SAID_YES)
            } else {
                dao.setState(u.id, DownloadState.ERROR, Failure.SAID_NO.name)
                onStopped(u, nameOf(computer), Failure.SAID_NO)
            }
        }
        poke()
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

    /**
     * Go on with [id] (paused, or stopped with its reason). One that came damaged twice starts
     * over: its checksum read again (the file may have changed on the phone) and a new upload on
     * the computer (the old one dropped there).
     */
    fun resume(id: Long) = scope.launch(Dispatchers.IO) {
        stopping -= id
        notBefore.remove(id)
        failures.remove(id)
        asks.remove(id)
        val u = dao.get(id)
        if (u != null && u.error == Failure.DAMAGED.name) {
            dao.update(u.copy(state = DownloadState.QUEUED, error = null, damaged = 0, sha256 = null, remoteId = null, sent = 0))
            if (u.remoteId != null) {
                val c = computers()
                c.target(u.computerId)?.let { c.client.uploadCancel(it, u.remoteId) }
            }
        } else {
            dao.setState(id, DownloadState.QUEUED)
        }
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
        asks.remove(id)
        notBefore.remove(id)
        _live.update { it - id }
        if (u == null) return@launch
        // It leaves its batch: "3 of 11" from now on.
        if (u.batch != null && u.state != DownloadState.DONE) dao.setBatchFiles(u.batch, (u.batchFiles - 1).coerceAtLeast(0))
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
            asks.remove(id)
            notBefore.remove(id)
            announced.remove(id)
            _live.update { it - id }
            dao.update(old.copy(computerId = computer, remoteId = null, sent = 0, state = DownloadState.QUEUED, error = null, savedIn = null, damaged = 0))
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
        const val PIECE = SendFlow.PIECE

        /**
         * Whether a send is worth keeping the app running for after [failures] tries in a row
         * without its computer, or [asks] questions its person there didn't answer (about ten
         * minutes of each): a computer that is off for the night isn't waited for with the phone
         * awake. It goes when the computer is back, with the app open or at the next look
         * (every quarter of an hour, with the app closed).
         */
        fun worthStaying(failures: Int, asks: Int): Boolean = failures < 12 && asks < 15

        /** How long before asking again whether the person at the computer said yes (the [n]th
         *  "waiting for a yes"): soon at first, then once a minute (their answer, when heard,
         *  sends it at once). The computer itself holds each ask a few seconds for the answer. */
        fun askWait(n: Int): Long = longArrayOf(5_000, 10_000, 20_000, 30_000, 60_000)[(n - 1).coerceIn(0, 4)]

        /**
         * The sends of [sends] an `upload-answer` is about: those waiting for a yes with its name
         * and size, else the one waiting with its size (the computer may have cleaned the name),
         * else none (more than one could be it: each asks again instead).
         */
        fun answeredSends(sends: List<UploadEntity>, answer: UploadAnswer): List<UploadEntity> {
            val waiting = sends.filter { it.error == SendFlow.WAITING_FOR_OK && it.state != DownloadState.DONE }
            return waiting.filter { it.name == answer.name && it.size == answer.size }
                .ifEmpty { waiting.filter { it.size == answer.size }.takeIf { it.size == 1 }.orEmpty() }
        }

        /** A new id for files sent together. */
        fun newBatch(): String = java.util.UUID.randomUUID().toString().replace("-", "").take(16)
    }
}
