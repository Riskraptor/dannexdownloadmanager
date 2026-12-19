package ke.co.kavangi.dannex.downloads

import android.content.Context
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.core.NetworkMoves
import ke.co.kavangi.dannex.core.Schedule
import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadDao
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.NoticeKind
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
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.io.File
import java.util.Calendar
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/** What adding a download did. */
sealed interface Added {
    /** Added as download [id]. */
    data class New(val id: Long) : Added

    /** The same address is already downloading here ([id]): not added twice. */
    data class Existing(val id: Long) : Added

    /** A file named [name] is already in its folder ([folder]) and Settings says to ask. */
    data class NameTaken(val name: String, val folder: String) : Added

    /** A file named [name] was there, and Settings says to skip it. */
    data class Skipped(val name: String) : Added
}

/**
 * The phone's own downloads: a queue that runs [Settings.filesAtOnce] at a time under the
 * person's rules ([Rules]: Wi-Fi only, roaming, the schedule's days and hours, the charger for
 * big files, room on the phone), retries as Settings says, and takes up where it was after a
 * stop, a crash or a reboot (each running download's parts are saved as it goes). The work runs
 * in the app; [TransfersWorker] keeps it running when the app is in the background or closed.
 */
class Downloads(
    internal val context: Context,
    internal val dao: DownloadDao,
    internal val takenDao: TakenDao,
    internal val storage: Storage,
    internal val settings: StateFlow<Settings>,
    private val net: StateFlow<NetState>,
    private val batterySaver: StateFlow<Boolean>,
    internal val notices: Notices,
    internal val computers: () -> Computers,
    private val keepAlive: () -> Unit,
    internal val scope: CoroutineScope,
    private val charging: StateFlow<Boolean> = MutableStateFlow(false),
    private val moves: NetworkMoves = NetworkMoves(net, scope),
    /** Before anything starts: the settings read, and after a restart what is to wait is paused. */
    private val beforeStart: suspend () -> Unit = {},
    /** Fetches what isn't one file at one address (videos, streams). */
    private val own: () -> OwnTransfers? = { null },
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

    internal val web: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(true)
        .retryOnConnectionFailure(true)
        .socketFactory(moves.sockets)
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
    /** Downloads already told to be waiting for room or for their folder (said once, not at every look). */
    private val told: MutableSet<Long> = java.util.Collections.newSetFromMap(ConcurrentHashMap())
    private val poke = Channel<Unit>(Channel.CONFLATED)
    internal val userAgent by lazy { userAgentOf(context) }
    internal val receiving by lazy { Receiving(this) }

    init {
        scope.launch(Dispatchers.IO) {
            // Running when the app last stopped: queued again, taken up where they were.
            dao.requeueRunning()
            beforeStart()
            forgetOld()
            for (unit in poke) schedule()
        }
        scope.launch {
            settings.map { s ->
                listOf(
                    s.filesAtOnce, s.wifiOnly, s.roaming, s.chargingForBig, s.bigFileMb, s.speedLimit, s.limitScheduleOn,
                    s.limitStart, s.limitEnd, s.limitDays, s.limitScheduledKbps, s.scheduleOn, s.scheduleStart,
                    s.scheduleEnd, s.scheduleDays, s.minFreeMb, s.historyDays,
                )
            }.distinctUntilChanged().collect { poke() }
        }
        scope.launch { net.map { listOf(it.connected, it.unmetered, it.roaming, it.local, it.vpn, it.portal, it.validated) }.distinctUntilChanged().collect { poke() } }
        scope.launch { charging.collect { poke() } }
        scope.launch { combine(items, _live) { a, _ -> a }.collect { if (busy()) keepAlive() } }
        scope.launch { combine(items, _live) { a, l -> a to l }.collect { (a, l) -> progressNotices(a, l) } }
    }

    fun poke() {
        poke.trySend(Unit)
    }

    /** Whether something runs or can run now (the foreground service is needed). */
    fun busy(): Boolean = jobs.isNotEmpty() || items.value.any { it.state == DownloadState.QUEUED && hold(it) == null }

    /** What the downloads that can't run now wait for. */
    fun waitsFor(): Set<Hold> =
        items.value.filter { it.state == DownloadState.QUEUED || it.state == DownloadState.WAITING }.mapNotNull(::hold).toSet()

    private fun conditions() = Conditions(
        net = net.value,
        charging = charging.value,
        now = Calendar.getInstance(),
        ignoreSchedule = ignoreSchedule,
        computerReachable = { item -> val n = net.value; n.local || n.vpn || isLoopback(item.url) || item.computerId?.let { computers().away(it) } == true },
        free = { item -> storage.freeFor(item).takeIf { it >= 0 } },
        folder = storage::reachable,
    )

    /** What [item] waits for now, or null when it may run. */
    fun hold(item: DownloadEntity): Hold? = Rules.hold(item, settings.value, conditions())

    /** Within the schedule's days and hours (or no schedule; a computer's files never wait for it). */
    fun inSchedule(): Boolean = ignoreSchedule || Schedule.allows(settings.value, Calendar.getInstance())

    fun startDespiteSchedule() {
        ignoreSchedule = true
        poke()
    }

    private fun isLoopback(url: String) = url.contains("://127.0.0.1") || url.contains("://[::1]") || url.contains("://localhost")

    private suspend fun schedule() {
        val s = settings.value
        val now = System.currentTimeMillis()
        val cal = Calendar.getInstance()
        limiter.setLimitKbps(Schedule.limitAt(s, cal))
        val runnable = dao.runnable()
        // Running ones the rules no longer allow: they wait (or pause, when the person wants a
        // download stopped by the network to stay stopped).
        for (item in runnable.filter { jobs.containsKey(it.id) }) {
            val h = hold(item) ?: continue
            jobs.remove(item.id)?.let {
                it.cancel()
                it.join()
            }
            val networkGone = h == Hold.NETWORK || h == Hold.WIFI || h == Hold.ROAMING
            if (networkGone && !s.resumeOnNetwork) dao.setState(item.id, DownloadState.PAUSED, h.code)
            else dao.setState(item.id, DownloadState.WAITING, h.code)
        }
        var slots = s.filesAtOnce - jobs.size
        var later = Long.MAX_VALUE
        for (item in dao.runnable()) {
            if (jobs.containsKey(item.id) || item.id in stopping) continue
            val h = hold(item)
            if (h != null) {
                if (item.state != DownloadState.WAITING || item.error != h.code) dao.setState(item.id, DownloadState.WAITING, h.code)
                // Room and folders are looked at again every half minute; the rest wake by themselves.
                if (h == Hold.SPACE || h == Hold.FOLDER) later = minOf(later, now + 30_000)
                continue
            }
            val at = notBefore[item.id] ?: 0
            if (at > now) {
                later = minOf(later, at)
                if (item.state != DownloadState.QUEUED) dao.setState(item.id, DownloadState.QUEUED, item.error)
                continue
            }
            if (slots <= 0) {
                if (item.state != DownloadState.QUEUED) dao.setState(item.id, DownloadState.QUEUED)
                continue
            }
            slots--
            start(item)
        }
        // The schedule: its next opening wakes the downloads even with the app closed, its end
        // stops the running ones (while the app runs). The speed limit's hours change the limit.
        val anyFromWeb = dao.runnable().any { it.computerId == null }
        if (s.scheduleOn && !ignoreSchedule && anyFromWeb) {
            Schedule.millisUntilOpen(cal, s.scheduleStart, s.scheduleEnd, s.scheduleDays)?.let { open ->
                if (open > 0) Schedule.wakeIn(context, open)
                val edge = if (open == 0L) Schedule.millisUntil(cal, s.scheduleEnd) else open
                later = minOf(later, now + edge)
            }
        }
        if (s.limitScheduleOn && jobs.isNotEmpty()) {
            val next = minOf(Schedule.millisUntil(cal, s.limitStart), Schedule.millisUntil(cal, s.limitEnd))
            later = minOf(later, now + next)
        }
        if (ignoreSchedule && !anyFromWeb) ignoreSchedule = false
        // One wake-up at the soonest time something can start or must stop (the previous replaced).
        wake?.cancel()
        wake = if (later != Long.MAX_VALUE) scope.launch {
            delay((later - now).coerceAtLeast(0))
            poke()
        } else {
            null
        }
        if (busy()) keepAlive()
        // Downloads waiting with the app closed: woken when what they wait for comes back.
        TransfersWorker.wakeFor(context, "downloads", Upkeep.wakes(dao.runnable().mapNotNull { Hold.of(it.error) }.toSet(), s))
    }

    private fun start(item: DownloadEntity) {
        val s = settings.value
        val connections = if (batterySaver.value) 1 else s.connections
        // A computer's file: over its trust, and through the tunnel when it is reached from anywhere.
        val client = item.computerId?.let { id -> computers().target(id)?.let { computers().client.clientFor(it) } } ?: web
        // A computer's file is asked with this phone's token (its outbox, its files; the older
        // "sent" list's addresses carry a key of their own, and the token is harmless there).
        val headers = item.computerId?.let { id ->
            computers().list.value.firstOrNull { it.caSha256 == id }?.let { computers().token(it) }?.let { mapOf("Authorization" to "Bearer $it") }
        }.orEmpty()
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
            moves = moves::count,
            allowed = { hold(item) == null },
        )
        jobs[item.id] = scope.launch(Dispatchers.IO) {
            dao.setState(item.id, DownloadState.RUNNING)
            val outcome = try {
                val videos = if (item.media != null) own() else null
                if (videos != null) {
                    videos.run(
                        item,
                        TransferKit(
                            client, limiter, storage, userAgent, connections, s.minFreeMb * Rules.MB,
                            inUse = { dir -> dao.namesInUse(dir).map { it.lowercase() }.toSet() },
                            report = { live -> _live.update { it + (item.id to live) } },
                            persist = { dao.upsert(it.copy(state = DownloadState.RUNNING)) },
                            moves = moves::count, allowed = { hold(item) == null },
                        ),
                    )
                } else {
                    transfer.run(asked)
                }
            } finally {
                jobs.remove(item.id)
                _live.update { it - item.id }
            }
            // The address it was asked at is the computer's of the moment: the row keeps its own.
            finished(
                item,
                when (outcome) {
                    is Transfer.Outcome.Done -> Transfer.Outcome.Done(outcome.item.copy(url = item.url))
                    is Transfer.Outcome.Failed -> Transfer.Outcome.Failed(outcome.problem, outcome.item.copy(url = item.url))
                },
            )
            poke()
        }
    }

    /** [before]'s try ended with [outcome]. */
    private suspend fun finished(before: DownloadEntity, outcome: Transfer.Outcome) {
        val s = settings.value
        when (outcome) {
            is Transfer.Outcome.Done -> {
                val d = outcome.item.copy(state = DownloadState.DONE, error = null, retries = 0, replace = false)
                dao.upsert(d)
                notBefore.remove(d.id)
                told.remove(d.id)
                val from = d.computerId?.let { id -> computers().list.value.firstOrNull { it.caSha256 == id } }
                if (from != null && d.sentId != null && !d.sentId.startsWith(Receiving.FILE)) computers().sentDone(from.caSha256, d.sentId)
                if (from != null && d.outboxId != null) computers().outboxDone(from.caSha256, d.outboxId)
                notices.done(d.id, d.fileName, from?.name, d.contentUri?.let(android.net.Uri::parse), savedIn(d))
            }
            is Transfer.Outcome.Failed -> {
                val d = outcome.item
                val retries = Rules.tries(before, d)
                when {
                    // A full phone: it waits for room and goes on by itself, said once.
                    outcome.problem == Problem.DISK_FULL -> {
                        dao.upsert(d.copy(state = DownloadState.WAITING, error = Hold.SPACE.code))
                        if (told.add(d.id)) notices.failed(d.id, d.fileName, context.getString(R.string.problem_disk_full_waiting), retry = false)
                    }
                    // Its memory card is out, or its folder's permission was taken back: it waits,
                    // with what it has, and goes on when the folder is there again.
                    outcome.problem == Problem.STORAGE && !storage.reachable(d) -> {
                        dao.upsert(d.copy(state = DownloadState.WAITING, error = Hold.FOLDER.code))
                        if (told.add(d.id)) notices.failed(d.id, d.fileName, context.getString(R.string.problem_folder_waiting), retry = false)
                    }
                    Rules.retries(s, outcome.problem, retries, net.value) -> {
                        notBefore[d.id] = System.currentTimeMillis() + Rules.retryDelay(s, retries)
                        dao.upsert(d.copy(state = DownloadState.QUEUED, retries = retries, error = outcome.problem.code))
                    }
                    else -> {
                        val kept = if (s.keepPartials || outcome.problem == Problem.CHANGED) {
                            d
                        } else {
                            storage.deletePart(d)
                            if (d.media != null) own()?.forget(d)
                            d.copy(segments = "[]", done = 0, partUri = null)
                        }
                        dao.upsert(kept.copy(state = DownloadState.ERROR, retries = retries, error = outcome.problem.code))
                        notices.failed(d.id, d.fileName, problemText(outcome.problem))
                    }
                }
            }
        }
    }

    /** The name of the folder [d]'s file is in, for "Saved in …". */
    fun savedIn(d: DownloadEntity): String? = when {
        d.treeUri != null -> settings.value.let { s ->
            (listOf(s.folderUri to s.folderLabel, s.receivedUri to s.receivedLabel) + s.kindFolders.values.map { it.first to it.second })
                .firstOrNull { d.treeUri.startsWith(it.first) && it.first.isNotEmpty() }?.second
        }
        else -> File(d.dir).let { dir ->
            val top = dir.parentFile?.name
            if (dir.name == Storage.FOLDER && top != null) "$top/${dir.name}" else dir.name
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
            Problem.WEB_PAGE -> if (own()?.looks == true) R.string.problem_page_look else R.string.problem_web_page
            Problem.TOO_BIG -> R.string.problem_too_big
            Problem.PROTECTED -> R.string.problem_protected
            Problem.NO_JOIN -> R.string.problem_no_join
            Problem.SIGN_IN -> R.string.problem_sign_in
            Problem.SITE_BUSY -> R.string.problem_site_busy
            Problem.NO_VIDEO -> R.string.problem_no_video
            null -> R.string.problem_network
        },
    )

    /** One notification per running download (Settings → Notifications → Progress), its buttons Pause and Cancel. */
    private var shownProgress = emptySet<Long>()

    private fun progressNotices(all: List<DownloadEntity>, live: Map<Long, Live>) {
        val s = settings.value
        val running = if (s.notifies(NoticeKind.PROGRESS)) all.filter { it.state == DownloadState.RUNNING && it.id in live } else emptyList()
        for (d in running) {
            val l = live.getValue(d.id)
            notices.progress(d.id, d.fileName, l.done, if (l.size > 0) l.size else d.size, l.speed, d.computerId?.let { id -> computers().list.value.firstOrNull { it.caSha256 == id }?.name }, l.step, l.recorded)
        }
        val gone = shownProgress - running.map { it.id }.toSet()
        // A download that stopped running without finishing or failing (paused, waiting) loses its notification.
        for (id in gone) if (all.firstOrNull { it.id == id }?.state.let { it != DownloadState.DONE && it != DownloadState.ERROR }) notices.cancelProgress(id)
        shownProgress = running.map { it.id }.toSet()
    }

    // ---- what the person does ----------------------------------------------------------------

    /**
     * Download [url] on the phone. Its name is the address's until the server names it; a
     * [title] given with a share names it when the address doesn't. A name already in its
     * folder is handled as [duplicates] says (Settings' choice when null; Ask answers
     * [Added.NameTaken] for the person to choose). From the browser: the [userAgent] it was asked
     * with and the [name] the site or the person gave it; a video's [page] and its parts
     * ([media]); the [queueId] it waits in.
     */
    suspend fun add(
        url: String,
        title: String? = null,
        referer: String? = null,
        cookies: String? = null,
        startNow: Boolean = true,
        folderUri: String? = null,
        duplicates: Duplicates? = null,
        name: String? = null,
        userAgent: String? = null,
        queueId: Long? = null,
        page: String? = null,
        media: String? = null,
    ): Added {
        val address = url.trim()
        dao.unfinished(address)?.let { d ->
            if (d.state == DownloadState.PAUSED || d.state == DownloadState.ERROR) resume(d.id)
            return Added.Existing(d.id)
        }
        val given = name?.let { Naming.sanitize(it) }?.takeIf { it.isNotBlank() }
        var name = given ?: Naming.fileName(null, address)
        if (given == null && (name == "download" || !name.contains('.')) && !title.isNullOrBlank()) name = Titles.niceTitle(title, referer ?: address)
        val folder = if (folderUri != null) storage.folderAt(folderUri) else storage.folder(settings.value, name)
        var replace = false
        if (storage.taken(folder, name)) {
            when (duplicates ?: settings.value.duplicates) {
                Duplicates.ASK -> return Added.NameTaken(name, folderName(folder))
                Duplicates.SKIP -> return Added.Skipped(name)
                Duplicates.REPLACE -> replace = true
                Duplicates.RENAME -> Unit
            }
        }
        if (!replace) name = storage.uniqueName(folder.dir, name, dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet())
        val id = dao.insert(
            DownloadEntity(
                url = address, referer = referer, cookies = cookies, title = title, fileName = name,
                dir = folder.dir.path, treeUri = folder.treeUri, destDir = folder.dest?.path, replace = replace,
                state = if (startNow) DownloadState.QUEUED else DownloadState.PAUSED,
                userAgent = userAgent, queueId = queueId, page = page, media = media,
            ),
        )
        poke()
        return Added.New(id)
    }

    private fun folderName(f: Storage.Folder): String = (f.dest ?: f.dir).let { d ->
        val top = d.parentFile?.name
        if (d.name == Storage.FOLDER && top != null) "$top/${d.name}" else d.name
    }

    /**
     * What computer [c] put in its outbox for this phone (its whole outbox, perhaps empty): a file
     * is saved here (asked with this phone's token), a link downloaded on this phone. Each once,
     * announced at once.
     */
    suspend fun receiveOutbox(c: ComputerEntity, t: Target, items: List<OutboxItem>) = receiving.outbox(c, t, items)

    /** Files computer [c] sent to this phone (Send to → Phone): each saved once, announced at once. */
    suspend fun receive(c: ComputerEntity, t: Target, sent: List<SentInfo>) = receiving.sent(c, t, sent)

    /** Save computer [c]'s finished download [id] (its list's) on the phone. */
    suspend fun saveFromComputer(c: ComputerEntity, id: Long, name: String, size: Long?) = receiving.fromComputer(c, id, name, size)

    fun pause(id: Long) = scope.launch(Dispatchers.IO) {
        // A live recording can't be gone on with later: stopped, it becomes its file.
        if (jobs.containsKey(id) && own()?.finish(id) == true) return@launch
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
        notices.cancelProgress(id)
        poke()
    }

    fun resume(id: Long) = scope.launch(Dispatchers.IO) {
        stopping -= id
        val d = dao.get(id) ?: return@launch
        if (d.state == DownloadState.DONE) return@launch
        notBefore.remove(id)
        told.remove(id)
        dao.upsert(d.copy(state = DownloadState.QUEUED, error = null, retries = 0))
        poke()
    }

    // Asked of the database, not of [items]: from a notification, or after a restart, the app may
    // have been started for this alone, and its list is still empty then.
    fun pauseAll() = scope.launch(Dispatchers.IO) { dao.runnable().forEach { pause(it.id).join() } }

    fun resumeAll() = scope.launch(Dispatchers.IO) { dao.stopped().forEach { resume(it.id).join() } }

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
        if (d.state != DownloadState.DONE) storage.deletePart(d)
        if (d.media != null) own()?.forget(d)
        if (deleteFile && d.state == DownloadState.DONE) deleteFinished(d)
        // Off the list at once; the computer that sent it is told afterwards (it may be out of
        // reach for a while, and the row mustn't wait for it).
        dao.delete(id)
        notices.cancel(id)
        notBefore.remove(id)
        stopping -= id
        poke()
        receiving.dismissed(d)
    }

    /** The finished file of [d] off the phone (its path, else its document). */
    internal suspend fun deleteFinished(d: DownloadEntity) {
        val f = File(d.dir, d.fileName)
        if (d.treeUri == null && f.exists()) {
            f.delete()
            storage.scan(f)
        } else {
            d.contentUri?.let {
                val uri = android.net.Uri.parse(it)
                runCatching<Unit> {
                    if (android.provider.DocumentsContract.isDocumentUri(context, uri)) android.provider.DocumentsContract.deleteDocument(context.contentResolver, uri)
                    else context.contentResolver.delete(uri, null, null)
                }
            }
        }
    }

    /**
     * Finished download [id]'s file moved into the folder [tree] (picked with Android's picker),
     * its row pointing there after. Null when it moved; otherwise why it stayed where it was.
     */
    suspend fun move(id: Long, tree: String): Storage.NotMoved? = withContext(Dispatchers.IO) {
        val d = dao.get(id)?.takeIf { it.state == DownloadState.DONE } ?: return@withContext Storage.NotMoved.FAILED
        storage.move(d, tree).fold(
            onSuccess = { saved ->
                // A document in a folder without a path: the row keeps that folder's address.
                val folder = if (saved.file == null) storage.folderAt(tree) else null
                dao.upsert(
                    d.copy(
                        fileName = saved.name, contentUri = saved.uri.toString(),
                        dir = saved.file?.parent ?: folder?.dir?.path ?: d.dir, treeUri = folder?.treeUri,
                    ),
                )
                null
            },
            onFailure = { (it as? Storage.Moving)?.why ?: Storage.NotMoved.FAILED },
        )
    }

    /** Put back download [d] removed a moment ago (Undo): its row as it was, its file untouched. */
    fun restore(d: DownloadEntity) = scope.launch(Dispatchers.IO) {
        dao.upsert(if (d.state == DownloadState.RUNNING) d.copy(state = DownloadState.QUEUED) else d)
        poke()
    }

    fun clearFinished() = scope.launch(Dispatchers.IO) { dao.clearFinished() }

    /** Finished downloads older than Settings → Privacy → Keep history leave the list (their files stay). */
    private suspend fun forgetOld() {
        val days = settings.value.historyDays
        if (days > 0) dao.clearFinishedBefore(System.currentTimeMillis() - days * 86_400_000L)
    }

    /** Totals for the notification: running count, speed, bytes done and to do. */
    fun totals(): Triple<Int, Long, Pair<Long, Long>> {
        val l = _live.value.values
        return Triple(jobs.size, l.sumOf { it.speed }, l.sumOf { it.done } to l.sumOf { it.size.coerceAtLeast(0) })
    }

    companion object {
        /** The phone's browser's own words, so sites answer as they answer the browser. */
        fun userAgentOf(context: Context): String = runCatching {
            android.webkit.WebSettings.getDefaultUserAgent(context)
        }.getOrNull() ?: "Mozilla/5.0 (Linux; Android ${android.os.Build.VERSION.RELEASE}; ${android.os.Build.MODEL}) " +
            "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
    }
}
