package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueNetwork
import ke.co.kavangi.dannex.data.QueueRun
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.QueueTerms
import java.util.Calendar

/** Where a queue stands at one moment. */
sealed interface Standing {
    /** Its downloads run; [until] the clock stops it (null: until its list is done). [early]: Start now was tapped. */
    data class Open(val until: Long? = null, val early: Boolean = false) : Standing

    /** It waits for its hour. */
    data class Closed(val opens: Long?) : Standing

    /** Stop was tapped; [opens]: its next start by the clock (null: only Start now). */
    data class Stopped(val opens: Long?) : Standing
}

/** The queue that starts next: what waits in it, and when. */
data class NextUp(val queue: QueueEntity, val at: Long, val files: Int)

/**
 * What holds a queue's downloads and what lets them go, apart from Android and from the clock
 * (each question is given its moment). Start now and Stop set the timetable aside until the
 * queue's next start; then the timetable counts again.
 */
object QueueRules {
    fun standing(q: QueueEntity, now: Calendar): Standing {
        val t = q.timetable
        val next = t?.nextOpening(now)
        if (q.run != QueueRun.TIMETABLE && aside(q, t, now)) {
            return if (q.run == QueueRun.STARTED) Standing.Open(early = t != null) else Standing.Stopped(next)
        }
        if (t == null) return Standing.Open()
        if (!t.open(now, q.doneAt)) return Standing.Closed(next)
        return Standing.Open(until = t.lastOpening(now)?.let { t.closing(it, now) })
    }

    /** Whether Start now or Stop still counts: until the first start after it was tapped. */
    private fun aside(q: QueueEntity, t: Timetable?, now: Calendar): Boolean {
        if (t == null) return true
        val tapped = (now.clone() as Calendar).apply { timeInMillis = q.runAt }
        return (t.nextOpening(tapped) ?: return true) > now.timeInMillis
    }

    /** When [standing] may be another one by the clock alone: the queue is to be looked at again then. */
    fun nextChange(q: QueueEntity, now: Calendar): Long? = when (val s = standing(q, now)) {
        is Standing.Open -> s.until ?: if (s.early) q.timetable?.nextOpening(now) else null
        is Standing.Closed -> s.opens
        is Standing.Stopped -> s.opens
    }

    /**
     * [q] as the person's "Start now" leaves it at [now]: within its hours it only takes back a
     * Stop, and goes on to stop by the clock; before them it runs until its list is done or its
     * hour comes.
     */
    fun started(q: QueueEntity, now: Calendar): QueueEntity {
        val plain = q.copy(run = QueueRun.TIMETABLE, runAt = 0)
        if (standing(plain, now) is Standing.Open) return plain
        return q.copy(run = QueueRun.STARTED, runAt = now.timeInMillis)
    }

    fun stopped(q: QueueEntity, now: Calendar): QueueEntity = q.copy(run = QueueRun.STOPPED, runAt = now.timeInMillis)

    /**
     * [next], what the person just made of [q]: hours given to a queue without a stop count from
     * their next start. Last night's, which passed before anyone chose them, would set its
     * downloads off at once. One that runs already and only lost its stop runs on.
     */
    fun edited(q: QueueEntity, next: QueueEntity, now: Calendar): QueueEntity {
        if (next.timetable == q.timetable || !next.timed || next.stops) return next
        val runsOn = q.timed && q.startMinute == next.startMinute && q.days == next.days && standing(q, now) is Standing.Open
        return if (runsOn) next else next.copy(doneAt = now.timeInMillis)
    }

    /** [q] once nothing of it is left at [now]: a run started by hand is over, its timetable counts again. */
    fun ranOut(q: QueueEntity, now: Long): QueueEntity =
        q.copy(doneAt = now, beganAt = null, run = if (q.run == QueueRun.STARTED) QueueRun.TIMETABLE else q.run)

    /**
     * [q] after the clock was set back: a moment it remembers that now lies ahead would hold it
     * for as long as the clock went back, so it becomes [now].
     */
    fun sane(q: QueueEntity, now: Long): QueueEntity {
        if (q.runAt <= now && q.doneAt <= now && (q.beganAt ?: 0) <= now) return q
        return q.copy(runAt = minOf(q.runAt, now), doneAt = minOf(q.doneAt, now), beganAt = q.beganAt?.coerceAtMost(now))
    }

    /** What [q] asks for its downloads at [now], beside Settings. */
    fun terms(q: QueueEntity, now: Calendar): QueueTerms = QueueTerms(
        hold = when (standing(q, now)) {
            is Standing.Open -> null
            is Standing.Closed -> Hold.SCHEDULE
            is Standing.Stopped -> Hold.STOPPED
        },
        wifiOnly = when (q.network) {
            QueueNetwork.SETTINGS -> null
            QueueNetwork.WIFI -> true
            QueueNetwork.ANY -> false
        },
        charging = q.charging,
    )

    /** Settings as they hold for a download of [q]: its own number of tries. */
    fun settingsFor(q: QueueEntity?, s: Settings): Settings = if (q == null || q.tries < 0) s else s.copy(retryCount = q.tries)

    /**
     * [items] (oldest first) in the order they take their places: those in no queue first, for
     * they wait for nobody's hour, then queue by queue, each in the order the person gave it.
     */
    fun inOrder(items: List<DownloadEntity>, queues: List<QueueEntity>): List<DownloadEntity> {
        val place = queues.withIndex().associate { (i, q) -> q.id to i }
        return items.sortedWith(compareBy({ d -> d.queueId?.let { place[it] } ?: -1 }, { it.queueOrder }))
    }

    /** The queue with [waiting] downloads (by its id) that starts next by the clock. */
    fun nextUp(queues: List<QueueEntity>, waiting: Map<Long, Int>, now: Calendar): NextUp? = queues.mapNotNull { q ->
        val files = waiting[q.id]?.takeIf { it > 0 } ?: return@mapNotNull null
        val at = when (val s = standing(q, now)) {
            is Standing.Open -> null
            is Standing.Closed -> s.opens
            is Standing.Stopped -> s.opens
        } ?: return@mapNotNull null
        NextUp(q, at, files)
    }.minByOrNull { it.at }
}

/**
 * The places downloads run in: a queue with a number of its own has that many to itself, all
 * others share Settings' number, and the phone never runs more than [MOST] together.
 */
class Slots(private val shared: Int, queues: List<QueueEntity>) {
    private val own = queues.filter { it.atOnce > 0 }.associate { it.id to it.atOnce }
    private val used = HashMap<Long, Int>()
    private var all = 0

    private fun group(queue: Long?): Long = queue?.takeIf { it in own } ?: SHARED

    /** A download of [queue] runs already. */
    fun occupy(queue: Long?) {
        val g = group(queue)
        used[g] = (used[g] ?: 0) + 1
        all++
    }

    /** A place for one more of [queue], taken if there is one. */
    fun take(queue: Long?): Boolean {
        val g = group(queue)
        if (all >= MOST || (used[g] ?: 0) >= (own[g] ?: shared)) return false
        occupy(queue)
        return true
    }

    companion object {
        const val MOST = 12
        private const val SHARED = 0L
    }
}
