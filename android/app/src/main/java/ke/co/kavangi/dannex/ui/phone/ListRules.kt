package ke.co.kavangi.dannex.ui.phone

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.queues.NextUp
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.torrent.TorrentView
import java.text.Collator
import java.util.Calendar
import java.util.Collections

/*
 * The Downloads page's list, apart from Android: what is a row, which rows a chip or a search
 * shows, in which order they come, and what they add up to.
 */

/** One line of the Downloads list: a download or a torrent. */
sealed interface Entry {
    val key: String
    val addedAt: Long

    /** Its name as the list shows it. */
    val title: String get() = when (this) {
        is Download -> d.fileName
        is Torrent -> t.name
    }

    val finished: Boolean

    /** Its size, or -1 while nobody said it; and what there is of it. */
    val size: Long
    val have: Long
    val speed: Long

    data class Download(val d: DownloadEntity, val live: Live?) : Entry {
        override val key get() = "d${d.id}"
        override val addedAt get() = d.addedAt
        val running get() = d.state == DownloadState.RUNNING

        /** A live broadcast is being recorded: stopped, it becomes its file. */
        val recording get() = running && live?.step == Live.Step.RECORDING
        override val finished get() = d.state == DownloadState.DONE
        override val size get() = if (d.size > 0) d.size else live?.size?.takeIf { it > 0 } ?: -1
        override val have get() = live?.done ?: d.done
        override val speed get() = live?.speed ?: 0
    }

    data class Torrent(val t: TorrentView) : Entry {
        override val key get() = "t${t.hash}"
        override val addedAt get() = t.addedAt
        override val finished get() = t.phase == TorrentPhase.COMPLETE || t.phase == TorrentPhase.SEEDING
        override val size get() = if (t.size > 0) t.size else -1
        override val have get() = t.done
        override val speed get() = t.downSpeed
    }
}

/** Whether the list says it as one that moves now, waits its turn, was paused, or failed. */
enum class Stage { RUNNING, WAITING, PAUSED, FAILED, DONE }

val Entry.stage: Stage
    get() = when (this) {
        is Entry.Download -> when (d.state) {
            DownloadState.RUNNING -> Stage.RUNNING
            DownloadState.QUEUED, DownloadState.WAITING -> Stage.WAITING
            DownloadState.PAUSED -> Stage.PAUSED
            DownloadState.ERROR -> Stage.FAILED
            DownloadState.DONE -> Stage.DONE
        }
        is Entry.Torrent -> when (t.phase) {
            TorrentPhase.METADATA, TorrentPhase.CHECKING, TorrentPhase.DOWNLOADING, TorrentPhase.MOVING -> Stage.RUNNING
            TorrentPhase.WAITING_WIFI -> Stage.WAITING
            TorrentPhase.PAUSED -> Stage.PAUSED
            TorrentPhase.ERROR -> Stage.FAILED
            TorrentPhase.SEEDING, TorrentPhase.COMPLETE -> Stage.DONE
        }
    }

/** The list's chips: by state, then by kind of file (as the desktop's categories). */
enum class Filter {
    ALL, UNFINISHED, FAILED, DONE, TORRENTS, VIDEOS, MUSIC, PICTURES, APPS, DOCUMENTS;

    fun takes(e: Entry): Boolean = when (this) {
        ALL -> true
        UNFINISHED -> !e.finished
        FAILED -> e.stage == Stage.FAILED
        DONE -> e.finished
        TORRENTS -> e is Entry.Torrent
        VIDEOS -> kindOf(e) == MediaKinds.Kind.VIDEO
        MUSIC -> kindOf(e) == MediaKinds.Kind.AUDIO
        PICTURES -> kindOf(e) == MediaKinds.Kind.IMAGE
        APPS -> kindOf(e) == MediaKinds.Kind.APP
        DOCUMENTS -> kindOf(e).let { it == MediaKinds.Kind.DOCUMENT || it == MediaKinds.Kind.ARCHIVE }
    }

    /** Always offered, with or without something to show. */
    val always: Boolean get() = this == ALL || this == UNFINISHED || this == DONE
}

private fun kindOf(e: Entry): MediaKinds.Kind? = (e as? Entry.Download)?.let { MediaKinds.kind(it.d.fileName) }

/** How many rows each chip has, of those the search finds ([query]). */
fun counts(entries: List<Entry>, query: String = ""): Map<Filter, Int> {
    val found = if (query.isBlank()) entries else entries.filter { matches(it, query) }
    return Filter.entries.associateWith { f -> found.count(f::takes) }
}

/** Whether [e] answers the search [words]: each of them in its name or its address's site. */
fun matches(e: Entry, words: String): Boolean {
    val all = words.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    if (all.isEmpty()) return true
    val site = (e as? Entry.Download)?.d?.url?.substringAfter("://", "")?.substringBefore('/')?.substringAfterLast('@').orEmpty()
    val text = "${e.title} $site".lowercase()
    return all.all { it in text }
}

/**
 * [entries] as the person orders them: the newest, the biggest or the fastest first, names from
 * A to Z in the phone's language ([names]); [reversed]: the other way round. [pace] is the speed
 * each is ordered by (looked at now and then, so the rows don't change places twice a second).
 */
fun inOrder(
    entries: List<Entry>,
    sort: ListSort,
    reversed: Boolean,
    pace: Map<String, Long> = emptyMap(),
    names: Collator = Collator.getInstance(),
): List<Entry> {
    val newest = compareByDescending<Entry> { it.addedAt }
    val order: Comparator<Entry> = when (sort) {
        ListSort.ADDED -> newest
        ListSort.NAME -> Comparator<Entry> { a, b -> byName(names, a.title, b.title) }.then(newest)
        ListSort.SIZE -> compareByDescending<Entry> { it.size }.then(newest)
        ListSort.SPEED -> compareByDescending<Entry> { pace[it.key] ?: 0L }.then(compareBy<Entry> { it.stage }).then(newest)
    }
    // Not Comparator.reversed(): Android has it only since 7.
    return entries.sortedWith(if (reversed) Collections.reverseOrder(order) else order)
}

/** Names in the language's order, the numbers in them by their value ("Part 2" before "Part 10"). */
internal fun byName(names: Collator, a: String, b: String): Int {
    val x = PIECES.findAll(a).map { it.value }.toList()
    val y = PIECES.findAll(b).map { it.value }.toList()
    for (i in 0 until minOf(x.size, y.size)) {
        val p = x[i]
        val q = y[i]
        val c = if (p[0].isDigit() && q[0].isDigit()) {
            val m = p.trimStart('0')
            val n = q.trimStart('0')
            if (m.length != n.length) m.length - n.length else m.compareTo(n)
        } else {
            names.compare(p, q)
        }
        if (c != 0) return c
    }
    return x.size - y.size
}

private val PIECES = Regex("\\d+|\\D+")

/**
 * [entries] by the day they were added: 0 today, 1 yesterday, 2 earlier, each in the order
 * given. A row's day never changes while it lives, so nothing moves between groups.
 */
internal fun byDay(entries: List<Entry>, now: Long = System.currentTimeMillis()): List<Pair<Int, List<Entry>>> {
    val cal = Calendar.getInstance().apply {
        timeInMillis = now
        set(Calendar.HOUR_OF_DAY, 0)
        set(Calendar.MINUTE, 0)
        set(Calendar.SECOND, 0)
        set(Calendar.MILLISECOND, 0)
    }
    val today = cal.timeInMillis
    cal.add(Calendar.DAY_OF_YEAR, -1)
    val yesterday = cal.timeInMillis
    fun day(e: Entry) = when {
        e.addedAt >= today -> 0
        e.addedAt >= yesterday -> 1
        else -> 2
    }
    return entries.groupBy(::day).map { it.key to it.value }
}

/** Everything unfinished, added up: the Now panel's figures. */
data class Totals(
    val running: Int = 0,
    val waiting: Int = 0,
    val paused: Int = 0,
    val failed: Int = 0,
    val speed: Long = 0,
    /** What those of known size hold, and how much of it is here. */
    val size: Long = 0,
    val done: Long = 0,
) {
    val unfinished: Int get() = running + waiting + paused + failed
    val left: Long get() = (size - done).coerceAtLeast(0)

    companion object {
        fun of(entries: List<Entry>): Totals {
            var t = Totals()
            for (e in entries) {
                if (e.finished) continue
                t = when (e.stage) {
                    Stage.RUNNING -> t.copy(running = t.running + 1)
                    Stage.WAITING -> t.copy(waiting = t.waiting + 1)
                    Stage.PAUSED -> t.copy(paused = t.paused + 1)
                    Stage.FAILED -> t.copy(failed = t.failed + 1)
                    Stage.DONE -> t
                }
                t = t.copy(speed = t.speed + e.speed)
                if (e.size > 0) t = t.copy(size = t.size + e.size, done = t.done + e.have.coerceIn(0, e.size))
            }
            return t
        }
    }
}

/**
 * The phone's free space when it is worth saying, or null: less than what is still to come
 * ([left]), or under [LOW] whatever comes.
 */
fun lowSpace(free: Long, left: Long): Long? = free.takeIf { it >= 0 && (it < LOW || left in (it + 1)..Long.MAX_VALUE) }

/** Under this the free space is always said. */
const val LOW = 1L shl 30

/** What the Downloads page shows. */
data class PhoneUi(
    val entries: List<Entry> = emptyList(),
    /** Every download and torrent there is, whatever chip or search is on. */
    val all: Int = 0,
    val counts: Map<Filter, Int> = emptyMap(),
    val totals: Totals = Totals(),
    val filter: Filter = Filter.ALL,
    val query: String = "",
    val sort: ListSort = ListSort.ADDED,
    val reversed: Boolean = false,
    val waitingForWifi: Boolean = false,
    /** The queue whose hour is next, and what waits in it. */
    val next: NextUp? = null,
    val nextSize: Long = 0,
    /** The phone's free space, when it is low ([lowSpace]). */
    val lowSpace: Long? = null,
    val batterySaver: Boolean = false,
    /**
     * The downloads and the torrents were read (false only in the app's first moments): before,
     * an empty list means "not read yet" and the screen shows its rows' shapes, never "Nothing
     * downloading" for a moment.
     */
    val loaded: Boolean = true,
) {
    /** What waits for a queue's hour while nothing else moves: the Now panel speaks of that hour. */
    val restsUntilNext: Boolean get() = next != null && totals.running == 0 && totals.paused + totals.failed == 0
}
