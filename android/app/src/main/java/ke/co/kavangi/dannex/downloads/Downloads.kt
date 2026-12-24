package ke.co.kavangi.dannex.downloads

import android.content.Context
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.BrowserWords
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.core.NetworkMoves
import ke.co.kavangi.dannex.core.Schedule
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadDao
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.NoticeKind
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.TakenDao
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Titles
import ke.co.kavangi.dannex.queues.QueueAlarm
import ke.co.kavangi.dannex.queues.QueueRules
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.queues.Slots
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
 * The phone's own downloads: run a few at a time ([Slots]), queue by queue ([Queues]), under the
 * person's rules ([Rules]: its queue's hours, Wi-Fi only, roaming, the charger for big files,
 * room on the phone), tried again as Settings or the queue says, and taken up where they were
 * after a stop, a crash or a reboot (each running download's parts are saved as it goes). The
 * work runs in the app; [TransfersWorker] keeps it running when the app is in the background or
 * closed. What is done to one download or its file by hand: `Handling.kt`.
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
    val queues: Queues = Queues(null, null),
    /** A queue's list is done: told, or everything else stopped, as the queue says. */
    private val queueEnded: suspend (Queues.Ended) -> Unit = {},
    /** Fetches what isn't one file at one address (videos, streams). */
    internal val own: () -> OwnTransfers? = { null },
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
        // What was given with a link (the browser's cookies, a share's) stays with its site.
        .addNetworkInterceptor(SiteCookies)
        .retryOnConnectionFailure(true)
        .socketFactory(moves.sockets)
        .build()

    private val jobs = ConcurrentHashMap<Long, Job>()
    private var wake: Job? = null
    private val lines = ConcurrentHashMap<Long, SpeedLine>()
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
            queues.prepare(settings.value)
            // Taken off the list with nobody left to undo it.
            finishRemoving(Long.MAX_VALUE)
            forgetOld()
            for (unit in poke) schedule()
        }
        scope.launch {
            settings.map { s ->
                listOf(
                    s.filesAtOnce, s.wifiOnly, s.roaming, s.chargingForBig, s.bigFileMb, s.speedLimit, s.limitScheduleOn,
                    s.limitStart, s.limitEnd, s.limitDays, s.limitScheduledKbps, s.minFreeMb, s.historyDays,
                )
            }.distinctUntilChanged().collect { poke() }
        }
        scope.launch { queues.list.collect { poke() } }
        scope.launch { net.map { listOf(it.connected, it.unmetered, it.roaming, it.local, it.vpn, it.portal, it.validated) }.distinctUntilChanged().collect { poke() } }
        scope.launch { charging.collect { poke() } }
        scope.launch { combine(items, _live) { a, _ -> a }.collect { if (busy()) keepAlive() } }
        scope.launch { combine(items, _live) { a, l -> a to l }.collect { (a, l) -> progressNotices(a, l) } }
    }

    fun poke() {
        poke.trySend(Unit)
    }

    /** Whether something runs or can run now (the foreground service is needed). */
    fun busy(): Boolean {
        if (jobs.isNotEmpty()) return true
        val queued = items.value.filter { it.state == DownloadState.QUEUED }
        if (queued.isEmpty()) return false
        val c = conditions()
        return queued.any { hold(it, c) == null }
    }

    /** What the downloads that can't run now wait for. */
    fun waitsFor(): Set<Hold> {
        val waiting = items.value.filter { it.state == DownloadState.QUEUED || it.state == DownloadState.WAITING }
        if (waiting.isEmpty()) return emptySet()
        val c = conditions()
        return waiting.mapNotNull { hold(it, c) }.toSet()
    }

    private fun conditions() = Conditions(
        net = net.value,
        charging = charging.value,
        queue = queues.termsAt(Calendar.getInstance()),
        computerReachable = { item -> val n = net.value; n.local || n.vpn || isLoopback(item.url) || item.computerId?.let { computers().away(it) } == true },
        free = { item -> storage.freeFor(item).takeIf { it >= 0 } },
        onDisk = storage::onDisk,
        folder = storage::reachable,
    )

    /** What [item] waits for now, or null when it may run. */
    fun hold(item: DownloadEntity): Hold? = hold(item, conditions())

    private fun hold(item: DownloadEntity, c: Conditions): Hold? = Rules.hold(item, settings.value, c)

    /** [id]'s speed over its last minute, oldest first (bytes a second, twice a second). */
    fun speeds(id: Long): List<Long> = lines[id]?.values().orEmpty()

    private fun isLoopback(url: String) = url.contains("://127.0.0.1") || url.contains("://[::1]") || url.contains("://localhost")

    private suspend fun schedule() {
        val s = settings.value
        val now = System.currentTimeMillis()
        queues.putClockRight()
        val cal = Calendar.getInstance()
        limiter.setLimitKbps(Schedule.limitAt(s, cal))
        queues.setLimits()
        val c = conditions()
        val runnable = dao.runnable()
        // Running ones the rules no longer allow: they wait (or pause, when the person wants a
        // download stopped by the network to stay stopped).
        for (item in runnable.filter { jobs.containsKey(it.id) }) {
            val h = hold(item, c) ?: continue
            // A broadcast can't wait: held by its queue (its hours, a stop) or by a network rule
            // (Wi-Fi only, roaming) its recording ends there, as Pause ends it, and what came
            // becomes its file (made without the network). A network gone for a moment only
            // makes it wait, and it records on after a jump.
            if (h != Hold.NETWORK && h != Hold.SIGN_IN && own()?.finish(item.id) == true) continue
            jobs.remove(item.id)?.let {
                it.cancel()
                it.join()
            }
            val networkGone = h == Hold.NETWORK || h == Hold.WIFI || h == Hold.ROAMING
            if (networkGone && !s.resumeOnNetwork) dao.setState(item.id, DownloadState.PAUSED, h.code)
            else dao.setState(item.id, DownloadState.WAITING, h.code)
        }
        val slots = Slots(s.filesAtOnce, queues.list.value)
        val inTurn = QueueRules.inOrder(dao.runnable(), queues.list.value)
        for (item in inTurn) if (jobs.containsKey(item.id)) slots.occupy(item.queueId)
        var later = Long.MAX_VALUE
        for (item in inTurn) {
            if (jobs.containsKey(item.id) || item.id in stopping) continue
            val h = hold(item, c)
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
            if (!slots.take(item.queueId)) {
                if (item.state != DownloadState.QUEUED) dao.setState(item.id, DownloadState.QUEUED)
                continue
            }
            start(item)
        }
        // The queues' hours: the next one at which something starts or stops wakes the downloads
        // even with the app closed. The speed limit's hours change the limit while something runs.
        val still = dao.runnable()
        val hour = queues.nextChange(still, cal)
        QueueAlarm.set(context, hour, now)
        if (hour != null) later = minOf(later, hour)
        if (s.limitScheduleOn && jobs.isNotEmpty()) {
            val next = minOf(Schedule.millisUntil(cal, s.limitStart), Schedule.millisUntil(cal, s.limitEnd))
            later = minOf(later, now + next)
        }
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
        val offline = still.filter { it.error == Hold.NETWORK.code }
        val wifiOnly = offline.isNotEmpty() && offline.all { c.queue(it)?.wifiOnly ?: s.wifiOnly }
        TransfersWorker.wakeFor(context, "downloads", Upkeep.wakes(still.mapNotNull { Hold.of(it.error) }.toSet(), s.copy(wifiOnly = wifiOnly)))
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
        val kit = TransferKit(
            http = client,
            limiter = queues.limiterFor(queues.of(item.queueId), limiter),
            storage = storage,
            userAgent = userAgent,
            connections = connections,
            minFree = s.minFreeMb * Rules.MB,
            inUse = { dir -> dao.namesInUse(dir).map { it.lowercase() }.toSet() },
            report = { live ->
                lines.getOrPut(item.id) { SpeedLine() }.add(live.speed)
                _live.update { it + (item.id to live) }
            },
            persist = { dao.saveRun(it.copy(state = DownloadState.RUNNING, error = null)) },
            moves = moves::count,
            // As its row is now: it may have gone to another queue since it started.
            allowed = { hold(items.value.firstOrNull { it.id == item.id } ?: item) == null },
        )
        jobs[item.id] = scope.launch(Dispatchers.IO) {
            dao.setState(item.id, DownloadState.RUNNING)
            queues.began(item.queueId)
            val outcome = try {
                val videos = if (item.media != null) own() else null
                if (videos != null) {
                    videos.run(item, kit)
                } else {
                    Transfer(
                        headers = headers, http = kit.http, limiter = kit.limiter, storage = kit.storage, userAgent = kit.userAgent, connections = kit.connections,
                        inUse = kit.inUse, report = kit.report, persist = kit.persist, moves = kit.moves, allowed = kit.allowed,
                    ).run(asked)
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
            dao.get(item.id)?.queueId?.let { queues.ended(it) }?.let { queueEnded(it) }
            poke()
        }
    }

    /** [before]'s try ended with [outcome]. */
    private suspend fun finished(before: DownloadEntity, outcome: Transfer.Outcome) {
        val s = QueueRules.settingsFor(queues.of(before.queueId), settings.value)
        when (outcome) {
            is Transfer.Outcome.Done -> {
                val d = outcome.item.copy(state = DownloadState.DONE, error = null, retries = 0, replace = false).forgotten()
                dao.saveRun(d)
                notBefore.remove(d.id)
                lines.remove(d.id)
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
                        dao.saveRun(d.copy(state = DownloadState.WAITING, error = Hold.SPACE.code))
                        if (told.add(d.id)) notices.failed(d.id, d.fileName, context.getString(R.string.problem_disk_full_waiting), retry = false)
                    }
                    // Its memory card is out, or its folder's permission was taken back: it waits,
                    // with what it has, and goes on when the folder is there again.
                    outcome.problem == Problem.STORAGE && !storage.reachable(d) -> {
                        dao.saveRun(d.copy(state = DownloadState.WAITING, error = Hold.FOLDER.code))
                        if (told.add(d.id)) notices.failed(d.id, d.fileName, context.getString(R.string.problem_folder_waiting), retry = false)
                    }
                    Rules.retries(s, outcome.problem, retries, net.value) -> {
                        notBefore[d.id] = System.currentTimeMillis() + Rules.retryDelay(s, retries)
                        dao.saveRun(d.copy(state = DownloadState.QUEUED, retries = retries, error = outcome.problem.code))
                    }
                    else -> {
                        val kept = if (s.keepPartials || outcome.problem == Problem.CHANGED) {
                            d
                        } else {
                            storage.deletePart(d)
                            if (d.media != null) own()?.forget(d)
                            d.copy(segments = "[]", done = 0, partUri = null)
                        }
                        dao.saveRun(kept.copy(state = DownloadState.ERROR, retries = retries, error = outcome.problem.code))
                        notices.failed(d.id, d.fileName, problemText(outcome.problem))
                    }
                }
            }
        }
    }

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
     * with and the [name] the site or the person gave it (kept whatever the server calls it); a
     * video's [page] and its parts ([media]); [privately]: from a private tab. It waits in queue [queueId]: the one Settings says
     * when null, none with [Queues.NONE].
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
        privately: Boolean = false,
    ): Added {
        val address = url.trim()
        dao.unfinished(address)?.let { d ->
            if (d.state == DownloadState.PAUSED || d.state == DownloadState.ERROR) resume(d.id)
            return Added.Existing(d.id)
        }
        val given = name?.let { Naming.sanitize(it) }?.takeIf { it.isNotBlank() }
        var name = given ?: Naming.fileName(null, address)
        if (given == null && (name == "download" || !name.contains('.')) && !title.isNullOrBlank()) name = Titles.niceTitle(title, referer ?: page ?: address)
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
        val queue = queueFor(queueId)
        if (queue != null && startNow && dao.runnableIn(queue) == 0) queues.addingToEmpty(queue)
        val id = dao.insert(
            DownloadEntity(
                url = address, referer = referer, cookies = cookies, title = title, fileName = name,
                dir = folder.dir.path, treeUri = folder.treeUri, destDir = folder.dest?.path, replace = replace,
                state = if (startNow) DownloadState.QUEUED else DownloadState.PAUSED,
                userAgent = userAgent, queueId = queue, queueOrder = queue?.let { lastPlace(it) } ?: 0, page = page, media = media,
                ownName = given != null, privately = privately,
            ),
        )
        poke()
        return Added.New(id)
    }

    /** The queue a new download goes to: [asked], else Settings' choice; null: none. */
    private fun queueFor(asked: Long?): Long? = when (val id = asked ?: settings.value.newQueue.toLong()) {
        Queues.NONE -> null
        else -> (queues.of(id) ?: queues.main).id
    }

    /** The place after queue [queue]'s last one (0 while nobody has ordered it: oldest first). */
    internal suspend fun lastPlace(queue: Long): Int = dao.lastOrder(queue)?.takeIf { it > 0 }?.plus(1) ?: 0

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
        stopped(id) { dao.setState(id, DownloadState.PAUSED) }
        notices.cancelProgress(id)
        poke()
    }

    /** [change] download [id] while it doesn't run: its transfer, if one does, ended first (what it has is saved). */
    internal suspend fun stopped(id: Long, change: suspend () -> Unit) {
        stopping += id
        try {
            jobs.remove(id)?.let {
                it.cancel()
                it.join()
            }
            change()
        } finally {
            stopping -= id
        }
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
        stopped(id) {
            val d = dao.get(id) ?: return@stopped
            if (d.state != DownloadState.DONE) storage.deletePart(d)
            if (d.media != null) own()?.forget(d)
            if (deleteFile && d.state == DownloadState.DONE) deleteFinished(d)
            // Off the list at once; the computer that sent it is told afterwards (it may be out of
            // reach for a while, and the row mustn't wait for it).
            dao.delete(id)
            notices.cancel(id)
            notBefore.remove(id)
            lines.remove(id)
            poke()
            receiving.dismissed(d)
        }
    }

    /**
     * Downloads [ids] off the list at once (with [deleteFile], their finished files too) and
     * really gone once [UNDO_MS] passed: until then [bringBack] puts them back as they were, with
     * what they had. An app stopped meanwhile removes them when it starts next.
     */
    fun removeSoon(ids: List<Long>, deleteFile: Boolean) = scope.launch(Dispatchers.IO) {
        for (id in ids) if (jobs.containsKey(id)) stopped(id) { dao.takeOff(listOf(id), System.currentTimeMillis(), deleteFile) }
        for (some in ids.chunked(400)) dao.takeOff(some, System.currentTimeMillis(), deleteFile)
        ids.forEach(notices::cancel)
        poke()
        delay(UNDO_MS + 500)
        finishRemoving(System.currentTimeMillis() - UNDO_MS)
    }

    /** Undo [removeSoon]. */
    fun bringBack(ids: List<Long>) = scope.launch(Dispatchers.IO) {
        ids.chunked(400).forEach { dao.putBack(it) }
        poke()
    }

    private suspend fun finishRemoving(before: Long) = dao.takenOff(before).forEach { remove(it.id, it.removeFile).join() }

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
        /** How long a download taken off the list can be brought back. */
        const val UNDO_MS = 8_000L

        /** The phone's browser's own words, so sites answer as they answer the browser. */
        fun userAgentOf(context: Context): String = BrowserWords.of(context)
    }
}
