package ke.co.kavangi.dannex.downloads

import android.content.Context
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadDao
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.TakenDao
import ke.co.kavangi.dannex.data.TakenEntity
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Titles
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.OutboxItem
import ke.co.kavangi.dannex.remote.SentInfo
import ke.co.kavangi.dannex.remote.Target
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/**
 * The phone's own downloads: a queue that runs [Settings.filesAtOnce] at a time, waits for Wi-Fi
 * when it should, retries after 2, 4, 8… s, and takes up where it was after a stop, a crash or
 * a reboot (each running download's parts are saved as it goes). The work runs in the app;
 * [TransfersWorker] keeps it running when the app is in the background or was closed.
 */
class Downloads(
    private val context: Context,
    private val dao: DownloadDao,
    private val takenDao: TakenDao,
    private val storage: Storage,
    private val settings: StateFlow<Settings>,
    private val net: StateFlow<NetState>,
    private val batterySaver: StateFlow<Boolean>,
    private val notices: Notices,
    private val computers: () -> Computers,
    private val keepAlive: () -> Unit,
    private val scope: CoroutineScope,
) {
    private val _read = MutableStateFlow<List<DownloadEntity>?>(null)

    /**
     * The downloads as [items] has them, or null until the database answered once: a screen
     * then tells "not read yet" (its rows' shapes) from "none" (its empty page).
     */
    val read: StateFlow<List<DownloadEntity>?> = _read.asStateFlow()

    val items: StateFlow<List<DownloadEntity>> = dao.observe().onEach { _read.value = it }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val _live = MutableStateFlow<Map<Long, Live>>(emptyMap())

    /** Each running download's progress and speed, twice a second. */
    val live: StateFlow<Map<Long, Live>> = _live.asStateFlow()

    val limiter = SpeedLimiter()

    private val web: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(true)
        .retryOnConnectionFailure(true)
        .build()

    private val jobs = ConcurrentHashMap<Long, Job>()
    private var wake: Job? = null

    /** "Start now" on the schedule's banner: the schedule is set aside until the list is done. */
    @Volatile
    var ignoreSchedule = false
        private set
    private val notBefore = ConcurrentHashMap<Long, Long>()
    /** Being paused or removed: the queue leaves it alone meanwhile (its transfer, stopping, saves
     *  its row as running one last time, and must not be started again from it). */
    private val stopping: MutableSet<Long> = java.util.Collections.newSetFromMap(ConcurrentHashMap())
    private val poke = Channel<Unit>(Channel.CONFLATED)
    private val userAgent by lazy { userAgentOf(context) }

    init {
        scope.launch(Dispatchers.IO) {
            // Running when the app last stopped: queued again, taken up where they were.
            dao.requeueRunning()
            for (unit in poke) schedule()
        }
        scope.launch {
            settings.map { listOf(it.filesAtOnce, it.wifiOnly, it.speedLimit, it.scheduleOn, it.scheduleStart, it.scheduleEnd) }
                .distinctUntilChanged().collect { _ ->
                val limit = settings.value.speedLimit
                limiter.setLimitKbps(limit)
                poke()
            }
        }
        scope.launch { net.map { it.connected to it.unmetered }.distinctUntilChanged().collect { poke() } }
        scope.launch { combine(items, _live) { a, _ -> a }.collect { if (busy()) keepAlive() } }
    }

    fun poke() {
        poke.trySend(Unit)
    }

    /** Whether something runs or can run now (the foreground service is needed). */
    fun busy(): Boolean = jobs.isNotEmpty() || items.value.any { it.state == DownloadState.QUEUED && canRunNow(it) }

    /** Whether the network allows [item] now (Wi-Fi only; a computer's file needs its local network). */
    private fun canRunNow(item: DownloadEntity): Boolean {
        val n = net.value
        if (!n.connected) return false
        if (item.computerId != null) return n.local || n.vpn || isLoopback(item.url) || computers().away(item.computerId)
        if (!inSchedule()) return false
        return !settings.value.wifiOnly || n.unmetered
    }

    /** Within the schedule's hours (or no schedule; a computer's files never wait for it). */
    fun inSchedule(): Boolean {
        val s = settings.value
        return !s.scheduleOn || ignoreSchedule ||
            ke.co.kavangi.dannex.core.Schedule.inWindow(ke.co.kavangi.dannex.core.Schedule.minuteOf(java.util.Calendar.getInstance()), s.scheduleStart, s.scheduleEnd)
    }

    fun startDespiteSchedule() {
        ignoreSchedule = true
        poke()
    }

    private fun isLoopback(url: String) = url.contains("://127.0.0.1") || url.contains("://[::1]") || url.contains("://localhost")

    private suspend fun schedule() {
        val s = settings.value
        val runnable = dao.runnable()
        val now = System.currentTimeMillis()
        // Running ones the network no longer allows: they wait.
        for (item in runnable.filter { jobs.containsKey(it.id) && !canRunNow(it) }) {
            jobs.remove(item.id)?.let {
                it.cancel()
                it.join()
            }
            dao.setState(item.id, DownloadState.WAITING)
        }
        var slots = s.filesAtOnce - jobs.size
        var later = Long.MAX_VALUE
        for (item in runnable) {
            if (jobs.containsKey(item.id) || item.id in stopping) continue
            if (!canRunNow(item)) {
                if (item.state != DownloadState.WAITING) dao.setState(item.id, DownloadState.WAITING)
                continue
            }
            val at = notBefore[item.id] ?: 0
            if (at > now) {
                later = minOf(later, at)
                if (item.state != DownloadState.QUEUED) dao.setState(item.id, DownloadState.QUEUED)
                continue
            }
            if (slots <= 0) {
                if (item.state != DownloadState.QUEUED) dao.setState(item.id, DownloadState.QUEUED)
                continue
            }
            slots--
            start(item)
        }
        // The schedule: its next start wakes the downloads even with the app closed, its end
        // stops the running ones (while the app runs).
        if (s.scheduleOn && !ignoreSchedule) {
            val cal = java.util.Calendar.getInstance()
            val edge = if (inSchedule()) s.scheduleEnd else s.scheduleStart
            if (runnable.any { it.computerId == null }) {
                ke.co.kavangi.dannex.core.Schedule.wakeAt(context, s.scheduleStart)
                later = minOf(later, now + ke.co.kavangi.dannex.core.Schedule.millisUntil(cal, edge))
            }
        }
        if (ignoreSchedule && runnable.none { it.computerId == null }) ignoreSchedule = false
        // One wake-up at the soonest time something can start or must stop (the previous replaced).
        wake?.cancel()
        wake = if (later != Long.MAX_VALUE) scope.launch {
            delay(later - now)
            poke()
        } else {
            null
        }
        if (busy()) keepAlive()
    }

    private fun start(item: DownloadEntity) {
        val s = settings.value
        val connections = if (batterySaver.value) 1 else s.connections
        // A computer's file: over its trust, and through the tunnel when it is reached from anywhere.
        val client = item.computerId?.let { id -> computers().target(id)?.let { computers().client.clientFor(it) } } ?: web
        // A computer's outbox asks for this phone's token (its older "sent" files carry a key of their own).
        val headers = if (item.outboxId != null) {
            computers().list.value.firstOrNull { it.caSha256 == item.computerId }
                ?.let { computers().token(it) }?.let { mapOf("Authorization" to "Bearer $it") }.orEmpty()
        } else {
            emptyMap()
        }
        // A computer's file is asked at the computer's address of the moment (its home address,
        // or through the tunnel), whatever address it had when it was sent.
        val target = item.computerId?.let { computers().target(it) }
        val asked = if (target != null) {
            val path = runCatching { java.net.URI(item.url).rawPath + (java.net.URI(item.url).rawQuery?.let { "?$it" } ?: "") }.getOrNull()
            if (path != null) item.copy(url = target.baseUrl + path, finalUrl = null) else item
        } else {
            item
        }
        val transfer = Transfer(
            headers = headers,
            http = client,
            limiter = limiter,
            storage = storage,
            userAgent = userAgent,
            connections = connections,
            inUse = { dir -> dao.namesInUse(dir).map { it.lowercase() }.toSet() },
            report = { live -> _live.update { it + (item.id to live) } },
            persist = { dao.upsert(it.copy(state = DownloadState.RUNNING)) },
        )
        jobs[item.id] = scope.launch(Dispatchers.IO) {
            dao.setState(item.id, DownloadState.RUNNING)
            val outcome = try {
                transfer.run(asked)
            } finally {
                jobs.remove(item.id)
                _live.update { it - item.id }
            }
            finished(outcome)
            poke()
        }
    }

    private suspend fun finished(outcome: Transfer.Outcome) {
        when (outcome) {
            is Transfer.Outcome.Done -> {
                val d = outcome.item.copy(state = DownloadState.DONE, error = null, retries = 0)
                dao.upsert(d)
                notBefore.remove(d.id)
                val from = d.computerId?.let { id -> computers().list.value.firstOrNull { it.caSha256 == id } }
                if (from != null && d.sentId != null) computers().sentDone(from.caSha256, d.sentId)
                if (from != null && d.outboxId != null) computers().outboxDone(from.caSha256, d.outboxId)
                if (settings.value.notifications) notices.done(d.id, d.fileName, from?.name, d.contentUri?.let(android.net.Uri::parse))
            }
            is Transfer.Outcome.Failed -> {
                val d = outcome.item
                val retries = d.retries + 1
                if (outcome.problem.retry && retries <= MAX_RETRIES) {
                    notBefore[d.id] = System.currentTimeMillis() + Backoff.after(retries)
                    dao.upsert(d.copy(state = DownloadState.QUEUED, retries = retries, error = outcome.problem.code))
                } else {
                    dao.upsert(d.copy(state = DownloadState.ERROR, retries = retries, error = outcome.problem.code))
                    if (settings.value.notifications) notices.failed(d.id, d.fileName, problemText(outcome.problem))
                }
            }
        }
    }

    fun problemText(p: Problem?): String = context.getString(
        when (p) {
            Problem.NETWORK -> R.string.problem_network
            Problem.SERVER -> R.string.problem_server
            Problem.GONE -> R.string.problem_gone
            Problem.DENIED -> R.string.problem_denied
            Problem.DISK_FULL -> R.string.problem_disk_full
            Problem.STORAGE -> R.string.problem_storage
            Problem.CHANGED -> R.string.problem_changed
            Problem.WEB_PAGE -> R.string.problem_web_page
            null -> R.string.problem_network
        },
    )

    // ---- what the person does ----------------------------------------------------------------

    /**
     * Download [url] on the phone. Its name is the address's until the server names it; a
     * [title] given with a share names it when the address doesn't.
     */
    suspend fun add(
        url: String,
        title: String? = null,
        referer: String? = null,
        cookies: String? = null,
        startNow: Boolean = true,
        folderUri: String? = null,
    ): Long {
        var name = Naming.fileName(null, url)
        if ((name == "download" || !name.contains('.')) && !title.isNullOrBlank()) name = Titles.niceTitle(title, referer ?: url)
        val folder = if (folderUri != null) storage.folderAt(folderUri) else storage.folder(settings.value, name)
        name = storage.uniqueName(folder.dir, name, dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet())
        val id = dao.insert(
            DownloadEntity(
                url = url.trim(), referer = referer, cookies = cookies, title = title, fileName = name,
                dir = folder.dir.path, treeUri = folder.treeUri,
                state = if (startNow) DownloadState.QUEUED else DownloadState.PAUSED,
            ),
        )
        poke()
        return id
    }

    /** Each send of the computers taken once, from either of their lists ([Intake]). */
    private val intake = Intake(
        book = object : Intake.Book {
            override suspend fun download(computer: String, id: String) = dao.findFrom(computer, id)?.state

            override suspend fun taken(computer: String) = takenDao.of(computer).associate { it.item to it.at }

            override suspend fun take(computer: String, id: String, at: Long) = takenDao.add(TakenEntity(computer, id, at))

            override suspend fun forget(computer: String, id: String) = takenDao.forget(computer, id)
        },
        hands = object : Intake.Hands {
            override suspend fun saveFile(c: ComputerEntity, t: Target, o: OutboxItem) {
                val folder = storage.folder(settings.value, o.name, received = true)
                val name = storage.uniqueName(folder.dir, Naming.sanitize(o.name), dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet())
                val id = dao.insert(
                    DownloadEntity(
                        url = t.baseUrl + "/api/outbox/" + o.id, fileName = name, dir = folder.dir.path, treeUri = folder.treeUri,
                        size = o.size, computerId = c.caSha256, outboxId = o.id, mime = o.mime,
                    ),
                )
                if (settings.value.notifications) notices.receiving(id, name, c.name)
            }

            override suspend fun downloadLink(c: ComputerEntity, o: OutboxItem, url: String) {
                add(url, title = o.name.takeIf { it.isNotBlank() })
            }

            override suspend fun saveSent(c: ComputerEntity, t: Target, s: SentInfo) {
                val folder = storage.folder(settings.value, s.name, received = true)
                val name = storage.uniqueName(folder.dir, Naming.sanitize(s.name), dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet())
                val url = if (s.url.startsWith("http")) s.url else t.baseUrl + (if (s.url.startsWith('/')) s.url else "/${s.url}")
                val id = dao.insert(
                    DownloadEntity(
                        url = url, fileName = name, dir = folder.dir.path, treeUri = folder.treeUri,
                        size = if (s.size > 0) s.size else -1, computerId = c.caSha256, sentId = s.id,
                    ),
                )
                if (settings.value.notifications) notices.receiving(id, name, c.name)
            }

            override suspend fun received(computer: String, id: String) {
                runCatching<Unit> { computers().outboxDone(computer, id) }
            }
        },
    )

    /**
     * What computer [c] put in its outbox for this phone (its whole outbox, perhaps empty): a file
     * is saved here (asked with this phone's token), a link downloaded on this phone. Each once,
     * announced at once.
     */
    suspend fun receiveOutbox(c: ComputerEntity, t: Target, items: List<OutboxItem>) {
        if (intake.outbox(c, t, items) > 0) poke()
    }

    /** Files computer [c] sent to this phone (Send to → Phone): each saved once, announced at once. */
    suspend fun receive(c: ComputerEntity, t: Target, sent: List<SentInfo>) {
        if (intake.sent(c, t, sent) > 0) poke()
    }

    fun pause(id: Long) = scope.launch(Dispatchers.IO) {
        stopping += id
        try {
            jobs.remove(id)?.let {
                it.cancel()
                it.join()
            }
            dao.setState(id, DownloadState.PAUSED)
        } finally {
            stopping -= id
        }
        poke()
    }

    fun resume(id: Long) = scope.launch(Dispatchers.IO) {
        stopping -= id
        val d = dao.get(id) ?: return@launch
        if (d.state == DownloadState.DONE) return@launch
        notBefore.remove(id)
        dao.upsert(d.copy(state = DownloadState.QUEUED, error = null, retries = 0))
        poke()
    }

    fun pauseAll() = scope.launch(Dispatchers.IO) {
        items.value.filter { it.state in setOf(DownloadState.QUEUED, DownloadState.RUNNING, DownloadState.WAITING) }
            .forEach { pause(it.id).join() }
    }

    fun resumeAll() = scope.launch(Dispatchers.IO) {
        items.value.filter { it.state in setOf(DownloadState.PAUSED, DownloadState.ERROR) }.forEach { resume(it.id).join() }
    }

    /**
     * Remove download [id] from the list; with [deleteFile], its file (or part file) too. A file
     * a computer sent, removed before it was saved, isn't offered again.
     */
    fun remove(id: Long, deleteFile: Boolean) = scope.launch(Dispatchers.IO) {
        stopping += id
        jobs.remove(id)?.let {
            it.cancel()
            it.join()
        }
        val d = dao.get(id) ?: return@launch
        File(d.dir, d.fileName + Storage.PART).delete()
        if (deleteFile && d.state == DownloadState.DONE) {
            val f = File(d.dir, d.fileName)
            if (f.exists()) {
                f.delete()
                storage.scan(f)
            } else {
                d.contentUri?.let { runCatching<Int> { context.contentResolver.delete(android.net.Uri.parse(it), null, null) } }
            }
        }
        // Off the list at once; the computer that sent it is told afterwards (it may be out of
        // reach for a while, and the row mustn't wait for it).
        dao.delete(id)
        notices.cancel(id)
        notBefore.remove(id)
        poke()
        if (d.state != DownloadState.DONE && d.computerId != null && d.sentId != null) {
            runCatching<Unit> { computers().sentDone(d.computerId, d.sentId) }
        }
        if (d.state != DownloadState.DONE && d.computerId != null && d.outboxId != null) {
            // Dismissed: not taken again while the computer still lists it (its answer may be lost).
            takenDao.add(TakenEntity(d.computerId, d.outboxId, System.currentTimeMillis()))
            runCatching<Unit> { computers().outboxDone(d.computerId, d.outboxId) }
        }
    }

    fun clearFinished() = scope.launch(Dispatchers.IO) { dao.clearFinished() }

    /** Totals for the notification: running count, speed, bytes done and to do. */
    fun totals(): Triple<Int, Long, Pair<Long, Long>> {
        val l = _live.value.values
        return Triple(jobs.size, l.sumOf { it.speed }, l.sumOf { it.done } to l.sumOf { it.size.coerceAtLeast(0) })
    }

    companion object {
        const val MAX_RETRIES = 8

        /** The phone's browser's own words, so sites answer as they answer the browser. */
        fun userAgentOf(context: Context): String = runCatching {
            android.webkit.WebSettings.getDefaultUserAgent(context)
        }.getOrNull() ?: "Mozilla/5.0 (Linux; Android ${android.os.Build.VERSION.RELEASE}; ${android.os.Build.MODEL}) " +
            "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
    }
}
