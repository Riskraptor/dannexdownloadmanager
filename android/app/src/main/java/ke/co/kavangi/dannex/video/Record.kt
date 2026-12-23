package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.Backoff
import ke.co.kavangi.dannex.downloads.DownloadFiles
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.TransferKit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

/** A live list read again and again, as one that only grows. */
object Growing {
    /** How many pieces before now a recording begins with: it starts at once, and near the moment it was asked for. */
    const val BEFORE = 3

    /** Whether something between [kept] and [now] is missed (the network was away for longer than the list goes back). */
    fun gap(kept: PieceList?, now: PieceList): Boolean {
        val last = kept?.pieces?.lastOrNull() ?: return false
        val first = now.pieces.firstOrNull() ?: return false
        return first.n > last.n + 1 || anew(last, now)
    }

    /** The broadcast's numbers began again (it was started anew). */
    private fun anew(last: Piece, now: PieceList) = now.pieces.isNotEmpty() && now.pieces.last().n < last.n

    /** [kept] with the pieces of [now] it hasn't; [gap]: a new stretch begins with them. */
    fun with(kept: PieceList?, now: PieceList, gap: Boolean): PieceList {
        val last = kept?.pieces?.lastOrNull()
        val news = when {
            last == null -> now.pieces.takeLast(BEFORE)
            anew(last, now) -> now.pieces
            else -> now.pieces.filter { it.n > last.n }
        }
        val starts = kept?.starts.orEmpty().toMutableList()
        val pieces = kept?.pieces.orEmpty().toMutableList()

        // Its stretches are numbered here: a live list forgets how many breaks came before it.
        var group = last?.group ?: 0
        var theirs = when {
            last == null -> news.firstOrNull()?.group
            gap -> null
            else -> now.pieces.firstOrNull { it.n == last.n }?.group ?: news.firstOrNull()?.group
        }
        for (p in news) {
            if (theirs != p.group) group++
            theirs = p.group
            pieces += p.copy(group = group, start = now.starts.getOrNull(p.start)?.let { place(it, starts) } ?: -1)
        }
        return PieceList(pieces, starts, now.live, now.target)
    }

    private fun place(start: Piece, starts: MutableList<Piece>): Int {
        val i = starts.indexOfFirst { it.url == start.url && it.from == start.from && it.key == start.key }
        if (i >= 0) return i
        starts += start
        return starts.lastIndex
    }
}

/** A live broadcast recorded piece by piece until it ends or is stopped; what came is kept through anything. */
internal class Recorder(private val streams: List<Stream>, private val kit: TransferKit, private val room: () -> Long, private val ended: () -> Boolean) {
    suspend fun run(): Unit = coroutineScope {
        val recording = launch { record() }
        while (recording.isActive) {
            if (ended()) {
                recording.cancelAndJoin()
                streams.forEach { it.settle() }
                break
            }
            delay(250)
        }
    }

    private enum class More { SOME, NONE, OVER }

    private suspend fun record() {
        var failures = 0
        while (true) {
            while (!kit.allowed()) delay(500)
            val began = System.nanoTime()
            val more = try {
                turn()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Refused) {
                throw e
            } catch (e: ProtectedMedia) {
                throw e
            } catch (e: DownloadFiles.NoRoom) {
                throw e
            } catch (e: IOException) {
                streams.forEach { it.settle() }
                // Its site stopped answering for good: the recording is what came.
                if (++failures > Pieces.TRIES) if (streams.all { it.recordedMs() > 0 }) return else throw e
                delay(Backoff.after(failures).coerceAtMost(10_000))
                continue
            }
            failures = 0
            val target = streams.minOf { it.recorded?.target ?: 6_000 }.coerceIn(1_000, 30_000)
            when (more) {
                More.OVER -> return
                More.NONE -> delay(target / 2)
                More.SOME -> delay((target - (System.nanoTime() - began) / 1_000_000).coerceAtLeast(500))
            }
        }
    }

    private suspend fun turn(): More {
        val now = coroutineScope { streams.map { async { it.read() } }.awaitAll() }
        val gap = streams.indices.any { Growing.gap(streams[it].recorded, now[it]) }
        val next = streams.mapIndexed { i, s -> Growing.with(s.recorded, now[i], gap) }
        val some = streams.indices.any { next[it].pieces.size > (streams[it].recorded?.pieces?.size ?: 0) }
        coroutineScope { streams.forEachIndexed { i, s -> launch { s.grow(next[i], kit.connections) } } }
        // It ends while what came still fits a second time: that is what putting it together takes.
        val free = room()
        val full = free >= 0 && free < streams.sumOf { it.bytes() } + kit.minFree + SPARE
        return if (full || now.none { it.live }) More.OVER else if (some) More.SOME else More.NONE
    }

    private companion object {
        const val SPARE = 32L * 1024 * 1024
    }
}

/** A video's streams shown as one download: their bytes together, the speed, saved every few seconds. */
internal class Meter(
    private val streams: List<Stream>,
    private val wanted: Wanted,
    /** The size the page gave, while the streams don't say theirs. */
    private val guess: Long,
    private val kit: TransferKit,
    private val keep: suspend (done: Long, size: Long) -> Unit,
) {
    fun done(): Long = streams.sumOf { it.bytes() }

    fun size(): Long {
        if (wanted.live) return -1
        val each = streams.map { it.size() }
        val all = if (each.all { it > 0 }) each.sum() else guess
        return if (all > 0) maxOf(all, done()) else -1
    }

    suspend fun <T> during(block: suspend CoroutineScope.() -> T): T = coroutineScope {
        val loop = launch { loop() }
        try {
            coroutineScope(block)
        } finally {
            loop.cancel()
            withContext(NonCancellable) { runCatching { keep(done(), size()) } }
        }
    }

    private suspend fun CoroutineScope.loop() {
        var last = done()
        var lastAt = System.nanoTime()
        var speed = 0.0
        var saved = lastAt
        while (isActive) {
            delay(500)
            val now = System.nanoTime()
            val bytes = done()
            val instant = ((bytes - last) * 1e9 / (now - lastAt).coerceAtLeast(1)).coerceAtLeast(0.0)
            speed = if (speed == 0.0) instant else speed * 0.6 + instant * 0.4
            last = bytes
            lastAt = now
            kit.report(
                Live(
                    bytes, size(), speed.toLong(), streams.sumOf { it.active() }.coerceAtLeast(1), step = if (wanted.live) Live.Step.RECORDING else null,
                    recorded = if (wanted.live) streams.first().recordedMs() else 0,
                ),
            )
            if (now - saved > 3_000_000_000L) {
                saved = now
                keep(bytes, size())
            }
        }
    }
}
