package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.DownloadDao
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.QueueDao
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueTally
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.WhenDone
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.QueueTerms
import ke.co.kavangi.dannex.downloads.SpeedLimiter
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.Calendar
import java.util.concurrent.ConcurrentHashMap

/**
 * The phone's queues: kept in the database, the main one always among them, changed one at a
 * time. What they hold and let go is decided by [QueueRules]; the downloads ([DownloadEntity.queueId])
 * are run by `downloads/Downloads.kt`, which asks here.
 */
class Queues(
    private val dao: QueueDao?,
    private val downloads: DownloadDao?,
    /** The main queue's hours, kept in Settings too: in its file and for an app that loses this database. */
    private val mirror: suspend (QueueEntity) -> Unit = {},
    private val clock: () -> Calendar = Calendar::getInstance,
) {
    private val _list = MutableStateFlow(listOf(QueueEntity.main()))

    /** Every queue, the main one first. */
    val list: StateFlow<List<QueueEntity>> = _list.asStateFlow()

    private val changing = Mutex()
    private val limiters = ConcurrentHashMap<Long, SpeedLimiter>()

    val main: QueueEntity get() = _list.value.first { it.id == QueueEntity.MAIN }

    fun of(id: Long?): QueueEntity? = if (id == null) null else _list.value.firstOrNull { it.id == id }

    /**
     * Read before anything runs. The first time, the main queue is made with the hours Settings
     * had ([s]) and takes the unfinished downloads from the internet, so that what waited for
     * those hours still does.
     */
    suspend fun prepare(s: Settings) = changing.withLock {
        val d = dao ?: return@withLock
        if (d.get(QueueEntity.MAIN) == null) {
            d.upsert(withHours(QueueEntity.main(), s))
            downloads?.intoMain(QueueEntity.MAIN)
        }
        read()
    }

    /** The hours of a settings file just read ([s]) become the main queue's. */
    suspend fun adopt(s: Settings) = change(QueueEntity.MAIN) { withHours(it, s) }

    private fun withHours(q: QueueEntity, s: Settings) = q.copy(
        timed = s.scheduleOn, startMinute = s.scheduleStart, stops = true, stopMinute = s.scheduleEnd,
        days = s.scheduleDays.takeIf { it and Days.ALL != 0 } ?: Days.ALL,
    )

    private suspend fun read() {
        val all = dao?.all() ?: return
        _list.value = all.sortedBy { if (it.id == QueueEntity.MAIN) Int.MIN_VALUE else it.position }
        limiters.keys.retainAll(all.map { it.id }.toSet())
    }

    private suspend fun write(q: QueueEntity) {
        if (dao != null) {
            dao.upsert(q)
            read()
        } else {
            _list.value = _list.value.map { if (it.id == q.id) q else it }
        }
        if (q.id == QueueEntity.MAIN) mirror(q)
    }

    /** Queue [id] as [edit] makes it of what it is now. */
    suspend fun change(id: Long, edit: (QueueEntity) -> QueueEntity) = changing.withLock {
        val now = of(id) ?: return@withLock
        val next = QueueRules.edited(now, edit(now).copy(id = id), clock())
        if (next != now) write(next)
    }

    /** A new queue, the last one; its id. */
    suspend fun add(q: QueueEntity): Long = changing.withLock {
        val place = (_list.value.maxOfOrNull { it.position } ?: 0) + 1
        val d = dao
        if (d == null) {
            val id = _list.value.maxOf { it.id } + 1
            _list.value += q.copy(id = id, position = place)
            return@withLock id
        }
        d.insert(q.copy(id = 0, position = place)).also { read() }
    }

    /** Queue [id] gone: its downloads go to the main one, after those there. The main one stays. */
    suspend fun remove(id: Long) = changing.withLock {
        if (id == QueueEntity.MAIN || of(id) == null) return@withLock
        downloads?.let { d ->
            val after = d.lastOrder(QueueEntity.MAIN) ?: 0
            d.inQueue(id).forEachIndexed { i, item -> d.place(item.id, QueueEntity.MAIN, after + 1 + i) }
        }
        if (dao != null) {
            dao.delete(id)
            read()
        } else {
            _list.value = _list.value.filter { it.id != id }
        }
    }

    /** A queue removed a moment ago put back (Undo) with the downloads it had. */
    suspend fun putBack(q: QueueEntity, items: List<Long>) = changing.withLock {
        dao?.upsert(q) ?: run { _list.value += q }
        items.forEachIndexed { i, id -> downloads?.place(id, q.id, i + 1) }
        read()
    }

    /** The queues in the order [ids] gives them (the main one stays first). */
    suspend fun reorder(ids: List<Long>) = changing.withLock {
        val now = _list.value.associateBy { it.id }
        ids.filter { it != QueueEntity.MAIN }.forEachIndexed { i, id -> now[id]?.let { write(it.copy(position = i + 1)) } }
    }

    /** Start now. */
    suspend fun start(id: Long) = change(id) { QueueRules.started(it, clock()) }

    /** Stop, until its next hour or Start now. */
    suspend fun stop(id: Long) = change(id) { QueueRules.stopped(it, clock()) }

    fun standing(q: QueueEntity, now: Calendar = clock()): Standing = QueueRules.standing(q, now)

    /**
     * What each queue asks at [now], worked out once per queue however many downloads ask.
     */
    fun termsAt(now: Calendar): (DownloadEntity) -> QueueTerms? {
        val known = HashMap<Long, QueueTerms>()
        return { item -> of(item.queueId)?.let { q -> synchronized(known) { known.getOrPut(q.id) { QueueRules.terms(q, now) } } } }
    }

    /** The speed limit of [queue]'s downloads within the whole app's, [outer]. */
    fun limiterFor(queue: QueueEntity?, outer: SpeedLimiter): SpeedLimiter =
        if (queue == null) outer else limiters.getOrPut(queue.id) { SpeedLimiter(outer = outer) }.apply { setLimitKbps(queue.limitKbps) }

    /** The limits as the queues say now, for downloads that run already. */
    fun setLimits() = _list.value.forEach { q -> limiters[q.id]?.setLimitKbps(q.limitKbps) }

    /** The clock was set back: moments the queues remember that now lie ahead are put right. */
    suspend fun putClockRight() {
        val now = clock().timeInMillis
        for (q in _list.value) if (QueueRules.sane(q, now) !== q) change(q.id) { QueueRules.sane(it, now) }
    }

    /** A download of queue [id] starts: its run began, if it hadn't. */
    suspend fun began(id: Long?) {
        if (of(id ?: return)?.beganAt == null) change(id) { it.copy(beganAt = it.beganAt ?: clock().timeInMillis) }
    }

    /**
     * A download is about to be added to queue [id] while nothing waits in it: one that runs "until
     * its list is done" has nothing to do with it before its next start.
     */
    suspend fun addingToEmpty(id: Long) = change(id) { q ->
        val open = standing(q) as? Standing.Open
        if (q.timed && !q.stops && open != null && !open.early) q.copy(doneAt = clock().timeInMillis) else q
    }

    /** What a queue's run came to, told once. */
    data class Ended(val queue: QueueEntity, val done: QueueTally, val failed: Int)

    /** The last download of queue [id] ended: what its run came to, or null when others of it still wait. */
    suspend fun ended(id: Long): Ended? = changing.withLock {
        val q = of(id) ?: return@withLock null
        val d = downloads ?: return@withLock null
        val since = q.beganAt ?: return@withLock null
        if (d.runnableIn(id) > 0) return@withLock null
        Ended(q, d.tally(id, since), d.failedIn(id)).also { write(QueueRules.ranOut(q, clock().timeInMillis)) }
    }

    /** When the next of the queues that [runnable] downloads are in starts or stops by the clock. */
    fun nextChange(runnable: List<DownloadEntity>, now: Calendar): Long? {
        val used = runnable.filter { it.computerId == null }.mapNotNull { it.queueId }.toSet()
        return _list.value.filter { it.id in used }.mapNotNull { QueueRules.nextChange(it, now) }.minOrNull()
    }

    /** The queue whose hour comes next among those something waits in. */
    fun nextUp(items: List<DownloadEntity>, now: Calendar = clock()): NextUp? =
        QueueRules.nextUp(_list.value, items.filter { waitsForQueue(it) }.groupingBy { it.queueId ?: 0 }.eachCount(), now)

    private fun waitsForQueue(d: DownloadEntity) =
        d.queueId != null && Hold.of(d.error).let { it == Hold.SCHEDULE || it == Hold.STOPPED }

    companion object {
        /** For `Downloads.add`: in no queue, whatever Settings says new downloads go to. */
        const val NONE = 0L

        /** Whether [q]'s end is to be told or to stop the rest. */
        fun tells(q: QueueEntity) = q.whenDone != WhenDone.NOTHING
    }
}
