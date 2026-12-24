package ke.co.kavangi.dannex.remote

import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.ComputerDao
import ke.co.kavangi.dannex.data.ComputerEntity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.ConcurrentHashMap

/** How a paired computer is reached now. */
enum class Link {
    /** Its list came, just now. */
    CONNECTED,

    /** Not asked yet since the app started. */
    CONNECTING,

    /** It didn't answer at its address: looked for on the local network. */
    LOOKING,

    /** It doesn't answer ([ComputerState.failure] says why as best it can be told). */
    OFFLINE,
}

/** The way a connected computer is reached. */
enum class Via {
    /** Its address on this network (Wi-Fi or a cable at home). */
    HOME,

    /** From anywhere, straight to it (iroh punched a direct path). */
    ANYWHERE_DIRECT,

    /** From anywhere, through an iroh relay (still end to end encrypted). */
    ANYWHERE_RELAYED,
}

data class ComputerState(
    val computer: ComputerEntity,
    val link: Link = Link.CONNECTING,
    val via: Via = Via.HOME,
    val failure: Failure? = null,
    /** The phone isn't on Wi-Fi or a cable: a computer at home can't be reached. */
    val noLocalNetwork: Boolean = false,
    /** Its last list (kept, shown dimmed, while it doesn't answer). */
    val list: ListAnswer? = null,
    val updatedAt: Long = 0,
    /** Links shared to it, waiting for it to answer. */
    val waiting: Int = 0,
) {
    val id get() = computer.caSha256
}

/**
 * The paired computers and what they are doing: each one's list asked every second while a
 * screen shows it, every few seconds otherwise while the app is used, rarely in the background,
 * and when it doesn't answer, after 2, 4, 8… up to 60 s, looking for it on the local network
 * meanwhile. What a computer sends this phone is in its outbox, handed to [onOutbox]; a DDM
 * without one lists its files in its list (`sent`), handed to [onSent].
 */
class Computers(
    private val dao: ComputerDao,
    val client: RemoteClient,
    private val vault: TokenVault,
    private val discovery: Discovery,
    private val net: StateFlow<NetState>,
    private val outbox: Outbox,
    private val scope: CoroutineScope,
    private val onSent: suspend (ComputerEntity, Target, List<SentInfo>) -> Unit,
    /** The tunnel's local port for a computer's iroh id at the addresses it said ([ReachAnswer.known],
     *  null: none known), for reaching it from anywhere (0: none). */
    private val tunnelPort: (String, String?) -> Int = { _, _ -> 0 },
    /** This phone's iroh NodeId (the tunnel started), or null. */
    private val myNode: () -> String? = { null },
    private val tunnelWay: (String) -> Tunnel.Way = { Tunnel.Way.NONE },
    private val onOutbox: suspend (ComputerEntity, Target, List<OutboxItem>) -> Unit = { _, _, _ -> },
    /** What waited on the phone went to the computer, which answered so (a post it looks up, a torrent it reads). */
    private val onPostSent: (ComputerEntity, ShareBody, AddAnswer) -> Unit = { _, _, _ -> },
    /** Where each computer is found, as it last said (`GET /api/reach`). */
    private val book: ReachBook = ReachBook(null),
) {
    /** Computers whose DDM has no outbox or events yet (older versions): not asked again. */
    private val noNode: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    private val noOutbox: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    private val noEvents: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    private val outboxAt = ConcurrentHashMap<String, Long>()
    private val listeners = ConcurrentHashMap<String, Job>()
    /** Computers reached through the tunnel now, with its port; others on the local network. */
    private val viaTunnel = ConcurrentHashMap<String, Int>()
    private val homeTriedAt = ConcurrentHashMap<String, Long>()
    /** Computers whose DDM doesn't say where it is found (older than 2.4): not asked again. */
    private val noReach: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    /** When each computer was last asked where it is found (since the network last changed). */
    private val whereAsked = ConcurrentHashMap<String, Long>()
    /** NodeIds the tunnel has a port for: told each newer address at once. */
    private val forwarded: MutableSet<String> = java.util.Collections.newSetFromMap(ConcurrentHashMap<String, Boolean>())
    @Volatile
    private var lookedAround = 0L
    private val _states = MutableStateFlow<Map<String, ComputerState>>(emptyMap())
    val states: StateFlow<Map<String, ComputerState>> = _states.asStateFlow()

    /** What the person at a computer answered about a file this phone sends (its authority and
     *  `event: upload-answer`), heard while its events are listened to: the send goes at once
     *  (or says no) rather than at its next try. */
    private val _uploadAnswers = MutableSharedFlow<Pair<String, UploadAnswer>>(extraBufferCapacity = 16)
    val uploadAnswers: SharedFlow<Pair<String, UploadAnswer>> = _uploadAnswers.asSharedFlow()

    /** What a computer found in a post this phone shared (its authority and `event: post`),
     *  heard while its events are listened to ([PostLooks] asks otherwise). */
    private val _postAnswers = MutableSharedFlow<Pair<String, PostLook>>(extraBufferCapacity = 16)
    val postAnswers: SharedFlow<Pair<String, PostLook>> = _postAnswers.asSharedFlow()

    /** The computers in the order they were paired. */
    private val _list = MutableStateFlow<List<ComputerEntity>>(emptyList())
    val list: StateFlow<List<ComputerEntity>> = _list.asStateFlow()

    /**
     * Whether [list] was read from the phone's database yet: until then an empty list means
     * "not read yet" (a screen shows the computers' shapes), never "no computer paired".
     */
    private val _loaded = MutableStateFlow(false)
    val loaded: StateFlow<Boolean> = _loaded.asStateFlow()

    /** How often to ask: a screen shows the computers, the app is in front, or neither. */
    enum class Pace(val everyMs: Long) { WATCHED(1_000), FOREGROUND(5_000), BACKGROUND(30_000) }

    private val pace = MutableStateFlow(Pace.FOREGROUND)
    private val pollers = ConcurrentHashMap<String, Job>()
    private val wake = ConcurrentHashMap<String, Channel<Unit>>()
    private val tokens = ConcurrentHashMap<String, String>()

    init {
        scope.launch {
            dao.observe().collect { all ->
                _list.value = all
                val ids = all.map { it.caSha256 }.toSet()
                _states.update { old ->
                    all.associate { c ->
                        val prev = old[c.caSha256]
                        c.caSha256 to (prev?.copy(computer = c) ?: ComputerState(c, waiting = outbox.forComputer(c.caSha256).size))
                    }
                }
                _loaded.value = true
                (pollers.keys - ids).forEach { id -> pollers.remove(id)?.cancel(); wake.remove(id) }
                all.filter { !pollers.containsKey(it.caSha256) }.forEach { start(it.caSha256) }
                if (all.isEmpty()) discovery.stop()
            }
        }
        // A new network: ask every computer at once rather than at the end of its wait.
        scope.launch {
            net.map { it.connected to it.local }.distinctUntilChanged().collect {
                whereAsked.clear()
                refresh()
            }
        }
        // A computer seen on the local network under another address: it moved there.
        scope.launch {
            discovery.seen.collect { seen ->
                for (s in seen.values) {
                    // Matched by its DDM id (pairing's `computer`), or by its authority.
                    val c = _list.value.firstOrNull { (s.id != null && it.computerId == s.id) || it.caSha256 == s.caSha256 } ?: continue
                    if (s.node != null && s.node != c.nodeId) dao.setNode(c.caSha256, s.node)
                    if (c.host != s.host || c.port != s.port) {
                        dao.moveTo(c.caSha256, s.host, s.port)
                        wake[c.caSha256]?.trySend(Unit)
                    }
                }
            }
        }
    }

    fun setPace(p: Pace) {
        val was = pace.value
        pace.value = p
        if (p == Pace.BACKGROUND) listeners.values.forEach { it.cancel() }
        if (p.everyMs < was.everyMs) refresh()
    }

    /** Ask every computer now. */
    fun refresh() = wake.values.forEach { it.trySend(Unit) }

    fun refresh(id: String) = wake[id]?.trySend(Unit)

    fun state(id: String): ComputerState? = _states.value[id]

    /** The token of computer [c], opened once and kept in memory. */
    fun token(c: ComputerEntity): String? =
        tokens[c.caSha256] ?: vault.open(TokenVault.Sealed(c.tokenCipher, c.tokenIv))?.also { tokens[c.caSha256] = it }

    /** How to reach computer [c] now: its home address, or the tunnel when it is reached from anywhere. */
    fun target(c: ComputerEntity) = RemoteClient.target(c, token(c), viaTunnel[c.caSha256] ?: 0)

    fun target(id: String): Target? = _list.value.firstOrNull { it.caSha256 == id }?.let(::target)

    private fun start(id: String) {
        val ch = Channel<Unit>(Channel.CONFLATED)
        wake[id] = ch
        pollers[id] = scope.launch(Dispatchers.IO) {
            var failures = 0
            while (true) {
                val c = _list.value.firstOrNull { it.caSha256 == id } ?: break
                val ok = poll(c, failures)
                failures = if (ok) 0 else failures + 1
                val wait = if (ok) pace.value.everyMs else Backoff.after(failures)
                // Asked again after the wait, or at once when woken (a network change, an action).
                withTimeoutOrNull(wait) { ch.receive() }
            }
        }
    }

    /**
     * Ask computer [c] for its list once; whether it answered. Its home address first (fastest,
     * nothing leaves the network), then from anywhere through the tunnel when it has an iroh id;
     * while reached from anywhere, the home address is tried again now and then, and at once
     * when the network changes.
     */
    private suspend fun poll(kept: ComputerEntity, failures: Int): Boolean {
        var c = kept
        val id = c.caSha256
        val wasAway = viaTunnel.containsKey(id)
        val n = net.value
        val loopback = c.host == "127.0.0.1" || c.host == "::1" || c.host.equals("localhost", true)
        val token = token(c)
        if (token == null) {
            set(id) { it.copy(link = Link.OFFLINE, failure = Failure.NOT_PAIRED, noLocalNetwork = false) }
            return false
        }
        val homePossible = loopback || n.local || n.vpn
        val now = System.currentTimeMillis()
        val tryHome = homePossible && (viaTunnel[id] == null || now - (homeTriedAt[id] ?: 0) > 30_000)
        var r: RemoteResult<ListAnswer>? = null
        var via = Via.HOME
        if (tryHome) {
            homeTriedAt[id] = now
            val (here, answer) = listAtHome(c, token)
            c = here
            r = answer
            if (r is RemoteResult.Ok) viaTunnel.remove(id)
        }
        val lostAtHome = r == null || (r is RemoteResult.Err && r.failure in setOf(Failure.UNREACHABLE, Failure.REFUSED, Failure.UNTRUSTED))
        val node = c.nodeId
        if (lostAtHome && node != null && n.connected) {
            val port = viaTunnel[id] ?: tunnelPort(node, book.get(id)?.known()).takeIf { it > 0 }?.also { forwarded += node }
            android.util.Log.i("DdmReach", "${c.name}: not at home (${(r as? RemoteResult.Err)?.failure}); tunnel port ${port ?: "none"}")
            if (port != null) {
                val viaR = client.list(RemoteClient.target(c, token, port))
                android.util.Log.i(
                    "DdmReach",
                    "${c.name}: from anywhere: ${if (viaR is RemoteResult.Ok) "answered (${tunnelWay(node)})" else "$viaR ${Tunnel.error().orEmpty()}"}",
                )
                if (viaR is RemoteResult.Ok || r == null || (viaR as RemoteResult.Err).failure !in setOf(Failure.UNREACHABLE, Failure.REFUSED)) {
                    r = viaR
                }
                if (viaR is RemoteResult.Ok) {
                    viaTunnel[id] = port
                    via = if (tunnelWay(node) == Tunnel.Way.RELAYED) Via.ANYWHERE_RELAYED else Via.ANYWHERE_DIRECT
                    if (homePossible) lookAround()
                }
            }
        }
        if (r == null) {
            set(id) { it.copy(link = Link.OFFLINE, noLocalNetwork = !homePossible, failure = Failure.UNREACHABLE) }
            return false
        }
        val t = target(c)
        when (r) {
            is RemoteResult.Ok -> {
                if (failures > 0 || (via == Via.HOME && wasAway)) discovery.stop()
                set(id) {
                    it.copy(
                        link = Link.CONNECTED, via = via, failure = null, noLocalNetwork = false, list = r.value,
                        updatedAt = System.currentTimeMillis(), waiting = outbox.forComputer(id).size,
                    )
                }
                if (System.currentTimeMillis() - c.lastSeen > 60_000) dao.seen(id, System.currentTimeMillis())
                sendNode(c, t)
                learnWhere(c, t)
                flushOutbox(c, t)
                // The outbox first: a DDM that has one lists each file there and in the list's
                // `sent` too (for its web page), under the same id. The phone takes them from the
                // outbox alone; the list's are for a DDM without one.
                checkOutbox(c, t, force = false)
                if (r.value.sent.isNotEmpty() && id in noOutbox) onSent(c, t, r.value.sent)
                listen(c)
                return true
            }
            is RemoteResult.Err -> {
                val lost = r.failure in setOf(Failure.UNREACHABLE, Failure.REFUSED, Failure.UNTRUSTED)
                // Not at its address: perhaps it moved; look for it on the local network.
                if (lost && homePossible) discovery.start()
                set(id) {
                    it.copy(
                        link = if (lost && homePossible && discovery.looking.value && failures < 3) Link.LOOKING else Link.OFFLINE,
                        failure = r.failure, noLocalNetwork = !homePossible,
                    )
                }
                return false
            }
        }
    }

    /**
     * The list from computer [c] on the local network: at the address kept and, at the same time,
     * at the others it said ([ReachAnswer.home]), the first to answer winning; one that answers
     * elsewhere is moved there (a new address from the router, a cable instead of Wi-Fi), and the
     * computer as it is now comes back with the answer.
     */
    private suspend fun listAtHome(c: ComputerEntity, token: String): Pair<ComputerEntity, RemoteResult<ListAnswer>> {
        val elsewhere = book.get(c.caSha256)?.homeElsewhere(c.host, c.port).orEmpty().take(3)
        if (elsewhere.isEmpty()) return c to client.list(RemoteClient.target(c, token))
        return coroutineScope {
            val places = listOf(c) + elsewhere.map { (h, p) -> c.copy(host = h, port = p) }
            val answers = Channel<Pair<ComputerEntity, RemoteResult<ListAnswer>>>(places.size)
            val asks = places.map { at -> launch { answers.send(at to client.list(RemoteClient.target(at, token), HOME_DEADLINE_MS)) } }
            var atKept: RemoteResult<ListAnswer> = RemoteResult.Err(Failure.UNREACHABLE)
            repeat(places.size) {
                val (at, answer) = answers.receive()
                if (answer is RemoteResult.Ok) {
                    asks.forEach { it.cancel() }
                    if (at !== c) {
                        android.util.Log.i("DdmReach", "${c.name}: at home under ${at.host}:${at.port} now")
                        dao.moveTo(c.caSha256, at.host, at.port)
                    }
                    return@coroutineScope at to answer
                }
                if (at === c) atKept = answer
            }
            c to atKept
        }
    }

    /**
     * Where computer [c] is found now, asked every 10 minutes and after a network change, kept
     * across starts: the tunnel dials that whole address (a newer one at once), with no address
     * lookup, and at home its other addresses are tried when the one kept stops answering.
     */
    private suspend fun learnWhere(c: ComputerEntity, t: Target) {
        val id = c.caSha256
        if (id in noReach) return
        val now = System.currentTimeMillis()
        if (now - (whereAsked[id] ?: 0) < WHERE_EVERY_MS) return
        whereAsked[id] = now
        when (val r = client.reach(t)) {
            is RemoteResult.Ok -> {
                val where = r.value
                val changed = book.put(id, where, now)
                where.node?.lowercase()?.let { if (it != c.nodeId) dao.setNode(id, it) }
                val node = where.node?.lowercase() ?: c.nodeId
                if (changed && node != null && node in forwarded) tunnelPort(node, where.known())
            }
            is RemoteResult.Err -> if (r.failure == Failure.NOT_SUPPORTED) noReach += id
        }
    }

    /**
     * Reached through the tunnel while on a local network: the computer may be right here under
     * an address of its own that changed, so it is looked for on the network (half a minute,
     * every five minutes at most); found, it is moved there and asked at home again.
     */
    private fun lookAround() {
        val now = System.currentTimeMillis()
        if (now - lookedAround < LOOK_EVERY_MS) return
        lookedAround = now
        discovery.start()
        scope.launch {
            delay(LOOK_FOR_MS)
            if (_states.value.values.none { it.link == Link.LOOKING }) discovery.stop()
        }
    }

    /**
     * This phone's NodeId, once, to a computer that doesn't have it (paired before the tunnel ran,
     * or by an older app): from then on it lets this phone in from anywhere.
     */
    private suspend fun sendNode(c: ComputerEntity, t: Target) {
        if (c.nodeSent || c.caSha256 in noNode) return
        val mine = myNode() ?: return
        when (val r = client.registerNode(t, mine)) {
            is RemoteResult.Ok -> {
                dao.setNodeSent(c.caSha256)
                r.value.node?.lowercase()?.let { if (it != c.nodeId) dao.setNode(c.caSha256, it) }
            }
            is RemoteResult.Err -> if (r.failure == Failure.NOT_SUPPORTED) noNode += c.caSha256
        }
    }

    /** Whether computer [id] is reached through the tunnel now (away from its network). */
    fun away(id: String): Boolean = viaTunnel.containsKey(id)

    /** The computer's outbox for this phone, every 15 s (at once when its events say so). */
    private suspend fun checkOutbox(c: ComputerEntity, t: Target, force: Boolean) {
        val id = c.caSha256
        if (id in noOutbox) return
        val now = System.currentTimeMillis()
        if (!force && now - (outboxAt[id] ?: 0) < 15_000) return
        outboxAt[id] = now
        when (val r = client.outbox(t)) {
            // Empty too: what it no longer lists was received there.
            is RemoteResult.Ok -> onOutbox(c, t, r.value)
            is RemoteResult.Err -> if (r.failure == Failure.NOT_SUPPORTED) noOutbox += id
        }
    }

    /**
     * The computer's events (Server-Sent Events) while the app is in front: its outbox, its
     * list and its progress heard of at once rather than at the next poll.
     */
    private fun listen(c: ComputerEntity) {
        val id = c.caSha256
        if (id in noEvents || listeners[id]?.isActive == true || pace.value == Pace.BACKGROUND) return
        listeners[id] = scope.launch(Dispatchers.IO) {
            val t = target(c)
            try {
                client.events(t).collect { event ->
                    when (event.name) {
                        "outbox" -> checkOutbox(c, target(c), force = true)
                        "upload-answer" -> Uploading.answer(event.data)?.let { _uploadAnswers.tryEmit(id to it) }
                        "post" -> postAnswer(event.data)?.let { _postAnswers.tryEmit(id to it) }
                        "ping" -> Unit
                        else -> wake[id]?.trySend(Unit)
                    }
                }
            } catch (e: java.io.IOException) {
                if (e.message?.contains("HTTP 404") == true) noEvents += id
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
            }
        }
    }

    private fun set(id: String, f: (ComputerState) -> ComputerState) =
        _states.update { m -> m[id]?.let { m + (id to f(it)) } ?: m }

    // ---- actions ------------------------------------------------------------------------------

    private suspend fun <T> withTarget(id: String, f: suspend (Target) -> RemoteResult<T>): RemoteResult<T> {
        val t = target(id) ?: return RemoteResult.Err(Failure.NOT_PAIRED)
        val r = f(t)
        if (r is RemoteResult.Err && r.failure == Failure.NOT_PAIRED) set(id) { it.copy(link = Link.OFFLINE, failure = Failure.NOT_PAIRED) }
        refresh(id)
        return r
    }

    suspend fun add(id: String, url: String, category: String? = null, queue: String? = null, start: Boolean = true) =
        withTarget(id) { client.add(it, url, category, queue, start) }

    suspend fun torrent(id: String, bytes: ByteArray, category: String? = null, queue: String? = null, start: Boolean = true) =
        withTarget(id) { client.torrent(it, bytes, category, queue, start) }

    /** Pause, start, remove or delete (removes the file too) downloads on computer [id]. */
    suspend fun act(id: String, action: String, ids: List<Long>): RemoteResult<ActAnswer> {
        // Shown at once; the next list says how it went.
        val status = when (action) {
            "pause" -> Status.STOPPED
            "start" -> Status.DOWNLOADING
            else -> null
        }
        set(id) { s ->
            val l = s.list ?: return@set s
            val downloads = when (action) {
                "remove", "delete" -> l.downloads.filterNot { it.id in ids }
                else -> l.downloads.map { d -> if (d.id in ids && status != null && !d.isDone) d.copy(status = status, speed = 0) else d }
            }
            s.copy(list = l.copy(downloads = downloads))
        }
        return withTarget(id) { client.act(it, action, ids) }
    }

    suspend fun queue(id: String, name: String, start: Boolean) = withTarget(id) { client.queue(it, name, start) }

    /**
     * Send what another app shared to computer [id]. When it can't be reached, it waits on the
     * phone ([Outbox]) and goes as soon as the computer answers: [RemoteResult.Err] with
     * [Failure.UNREACHABLE] then means "waiting".
     */
    suspend fun share(id: String, body: ShareBody, keepIfUnreachable: Boolean = true): RemoteResult<AddAnswer> {
        val r = withTarget(id) { client.share(it, body) }
        if (r is RemoteResult.Err && keepIfUnreachable &&
            r.failure in setOf(Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.REMOTE_OFF)
        ) {
            outbox.add(Outbox.Item(id, body, System.currentTimeMillis()))
            set(id) { it.copy(waiting = outbox.forComputer(id).size) }
        }
        return r
    }

    private suspend fun flushOutbox(c: ComputerEntity, t: Target) {
        for (item in outbox.forComputer(c.caSha256)) {
            val r = client.share(t, item.share)
            if (r is RemoteResult.Err && r.failure in setOf(Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY)) break
            // Sent, or refused for good (no link in it): either way it leaves the outbox.
            outbox.remove(item)
            // A post or a torrent: what the computer finds in it is followed, and said once it is known.
            (r as? RemoteResult.Ok)?.let { onPostSent(c, item.share, it.value) }
        }
        set(c.caSha256) { it.copy(waiting = outbox.forComputer(c.caSha256).size) }
    }

    /** How the look-up of a post shared to computer [id] stands (no list asked again for it). */
    suspend fun postLook(id: String, look: String): RemoteResult<PostLook> {
        val t = target(id) ?: return RemoteResult.Err(Failure.NOT_PAIRED)
        return client.postLook(t, look)
    }

    suspend fun sentDone(id: String, sentId: String) = withTarget(id) { client.sentDone(it, sentId) }

    suspend fun rename(id: String, name: String) {
        val n = name.trim()
        if (n.isNotEmpty()) dao.rename(id, n.take(60))
    }

    /** Saved or dismissed: the computer stops offering [item]. */
    suspend fun outboxDone(id: String, item: String) = withTarget(id) { client.outboxAck(it, item) }

    /** Unpair: the computer is told to forget this phone (when it can be reached), then it goes. */
    suspend fun unpair(id: String) {
        target(id)?.let { client.forget(it) }
        tokens.remove(id)
        outbox.dropComputer(id)
        book.drop(id)
        dao.delete(id)
    }

    /** Keep a computer just paired (or paired again: it replaces itself). */
    suspend fun save(host: String, port: Int, ca: Authority, answer: PairAnswer, node: String? = null, sentNode: Boolean = false): ComputerEntity {
        val sealed = vault.seal(answer.token)
        val now = System.currentTimeMillis()
        val existing = dao.get(ca.sha256)
        val c = ComputerEntity(
            caSha256 = ca.sha256,
            name = existing?.name ?: Trust.computerName(ca.der) ?: host,
            host = host,
            port = port,
            caDer = ca.der,
            deviceId = answer.id,
            tokenCipher = sealed.cipher,
            tokenIv = sealed.iv,
            pairedAt = existing?.pairedAt ?: now,
            lastSeen = now,
            nodeId = answer.node ?: node ?: existing?.nodeId,
            computerId = answer.computer ?: existing?.computerId,
            nodeSent = sentNode,
        )
        tokens[c.caSha256] = answer.token
        dao.upsert(c)
        return c
    }

    /** Wait until computer [id] has answered once (a screen just opened), at most [ms]. */
    suspend fun awaitFirst(id: String, ms: Long = 3_000) {
        val until = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < until && _states.value[id]?.link == Link.CONNECTING) delay(50)
    }

    private companion object {
        /** Each address at home asked at once: bounded, so the others are dropped at the first answer. */
        const val HOME_DEADLINE_MS = 15_000L
        const val WHERE_EVERY_MS = 10 * 60_000L
        const val LOOK_EVERY_MS = 5 * 60_000L
        const val LOOK_FOR_MS = 30_000L
    }
}
