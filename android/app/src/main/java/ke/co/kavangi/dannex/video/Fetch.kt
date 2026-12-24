package ke.co.kavangi.dannex.video

import android.net.Uri
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.downloads.Calls
import ke.co.kavangi.dannex.downloads.ContentRange
import ke.co.kavangi.dannex.downloads.DownloadFiles
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.Transfer
import ke.co.kavangi.dannex.downloads.TransferKit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile

/** A video's download stopped for a reason its row says. */
internal class Halted(val problem: Problem) : IOException(problem.code)

/** One stream of a video fetched into its work folder: a file in parts, or pieces in order. */
internal class Stream(
    private val i: Int,
    val src: Source,
    private val asking: Asking,
    private val work: Work,
    private val wanted: Wanted,
    private val kit: TransferKit,
) {
    private val dir = work.pieces(i)

    @Volatile
    private var now: Live? = null

    @Volatile
    private var list: PieceList? = null
    private val pieces = pieces(cleaned = true)

    private fun pieces(cleaned: Boolean) = Pieces(
        kit.http, kit.limiter, asking, dir, kit.moves, kit.allowed, cleaned = cleaned,
        room = { more -> if (dir.usableSpace.let { it in 0 until more + kit.minFree }) throw DownloadFiles.NoRoom(false, "needs $more more") },
    )

    private val whole get() = work.file(i)
    private val file get() = src.way == Source.FILE

    /** Bytes of it here. */
    fun bytes(): Long = when {
        !file -> pieces.bytes.get()
        whole.exists() -> whole.length()
        else -> now?.done ?: work.kept(i).done
    }

    /** All of it, as far as can be said by now; -1 when it can't. */
    fun size(): Long {
        val told = if (wanted.part) -1 else src.size.takeIf { it > 0 } ?: -1
        if (file) return now?.size?.takeIf { it > 0 } ?: (if (wanted.part) -1 else work.kept(i).size).takeIf { it > 0 } ?: told
        val l = list ?: return told
        val n = pieces.count.get()
        if (n >= l.pieces.size) return pieces.bytes.get()
        // The pieces that came say it better than a site's guess, once there are a few.
        return if (n < 4) told else pieces.bytes.get() * l.pieces.size / n
    }

    fun active(): Int = if (file) now?.connections ?: 0 else pieces.active.get()

    // ---- a file ----------------------------------------------------------------------------

    suspend fun fetch(connections: Int) {
        when {
            !file -> {
                val l = list()
                pieces.resume(l)
                pieces.load(l, atOnce = connections)
            }
            // Only a part of it: read from where it is while it is put together, when the site lets it.
            wanted.part && probe() -> Unit
            else -> transfer(connections)
        }
    }

    /** Whether the file can be read from its middle; its size is kept. */
    private suspend fun probe(): Boolean {
        val k = work.kept(i)
        if (k.finished && whole.exists()) return false
        if (k.resumable && k.size > 0) return true
        val found = withContext(Dispatchers.IO) {
            val calls = Calls()
            calls.during {
                calls.answer(kit.http.newCall(asking.request(src.url, 0, 0))).use { res ->
                    val type = res.header("Content-Type")?.substringBefore(';')?.trim()?.lowercase()
                    when {
                        res.code in listOf(401, 403, 404, 410) -> throw Refused(res.code)
                        !res.isSuccessful -> throw IOException("HTTP ${res.code}")
                        type == "text/html" -> throw Refused(403)
                        else -> Kept(size = ContentRange.of(res.header("Content-Range"))?.total ?: -1, resumable = res.code == 206)
                    }
                }
            }
        }
        if (!found.resumable || found.size <= 0) return false
        work.keep(i, found)
        return true
    }

    private suspend fun transfer(connections: Int) {
        val k = work.kept(i)
        if (k.finished && whole.exists()) return
        val t = Transfer(
            headers = asking.clean, http = kit.http, limiter = kit.limiter, storage = WorkFiles(whole, kit.minFree), userAgent = asking.userAgent, connections = connections,
            inUse = { emptySet() }, report = { now = it }, persist = { work.keep(i, kept(it)) }, moves = kit.moves, allowed = kit.allowed, keepName = true, rangeMax = src.chunk,
        )
        val item = DownloadEntity(
            url = src.url, referer = asking.referer, cookies = src.cookies, userAgent = asking.userAgent, fileName = whole.name, dir = work.dir.path, size = k.size, done = k.done,
            segments = k.segments, validator = k.validator, resumable = k.resumable, mime = k.mime,
        )
        when (val o = t.run(item)) {
            is Transfer.Outcome.Done -> work.keep(i, kept(o.item).copy(finished = true))
            is Transfer.Outcome.Failed -> {
                work.keep(i, kept(o.item))
                throw halted(o.problem)
            }
        }
    }

    private fun kept(d: DownloadEntity) = Kept(d.size, d.done, d.segments, d.validator, d.resumable, d.mime)

    // ---- pieces ----------------------------------------------------------------------------

    /** Its list: the one kept since it was first read, or read now; only the pieces of the part asked for. */
    private suspend fun list(): PieceList {
        recorded?.let { return it }
        val all = src.list ?: read()
        val l = if (wanted.part) Planner.crop(all, wanted.from, wanted.to) else all
        if (l.pieces.isEmpty()) throw LookFailed(Why.NONE)
        // The same stream at new addresses keeps its pieces; another one begins anew.
        work.before(i)?.let { old -> if (!alike(old, l)) dir.listFiles()?.forEach { it.delete() } }
        work.keepList(i, l)
        list = l
        return l
    }

    private fun alike(a: PieceList, b: PieceList): Boolean {
        fun shape(p: Piece) = p.ms to p.to - p.from
        return a.pieces.size == b.pieces.size && a.starts.size == b.starts.size && a.pieces.map(::shape) == b.pieces.map(::shape)
    }

    /** Its playlist as it is now. */
    suspend fun read(): PieceList = read(src.url, 0)

    private suspend fun read(url: String, depth: Int): PieceList = when (val h = Hls.read(Streams.text(kit.http, asking, url), url)) {
        // A page where a list was: its address ran out.
        null -> throw Refused(403)
        is HlsList.Protected -> throw ProtectedMedia()
        is HlsList.Media -> h.list
        is HlsList.Master -> {
            val v = h.variants.filter { src.lines <= 0 || it.height <= src.lines }.maxByOrNull { it.rate } ?: h.variants.firstOrNull()
            if (v == null || depth > 0) throw LookFailed(if (h.protectedMedia) Why.PROTECTED else Why.NONE) else read(v.url, depth + 1)
        }
    }

    // ---- recording -------------------------------------------------------------------------

    /** Its list as it is kept: of a broadcast, what is recorded so far, up to the first piece that is missing. */
    val recorded: PieceList? get() = list ?: work.list(i)?.let { if (wanted.live) unbroken(it) else it }?.also { list = it }

    private var reached = 0
    private var reachedMs = 0L

    /** How many of [l]'s pieces are through, from its beginning on. */
    @Synchronized
    private fun reach(l: PieceList): Int {
        while (reached < l.pieces.size && pieces.settled(reached.toLong())) reachedMs += l.pieces[reached++].ms
        return reached
    }

    /**
     * [l] up to its first missing piece: a turn was stopped in the middle, or failed. What came
     * after it goes too, so that the next turn asks for all of them again, in their order.
     */
    private fun unbroken(l: PieceList): PieceList {
        val n = reach(l)
        if (n == l.pieces.size) return l
        for (x in n until l.pieces.size) pieces.forget(x.toLong())
        return l.copy(pieces = l.pieces.take(n))
    }

    /** After a turn that didn't end. */
    fun settle() {
        val l = list ?: return
        val u = unbroken(l)
        if (u === l) return
        list = u
        pieces.resume(u)
    }

    /** Of [next], the list now, what isn't here yet is fetched. */
    suspend fun grow(next: PieceList, connections: Int) {
        val old = recorded
        val from = old?.pieces?.size ?: 0
        if (old != null && pieces.count.get() == 0) pieces.resume(old)
        if (next.pieces.size == from) return
        work.keepList(i, next)
        list = next
        pieces.load(next, from, connections)
        // Their addresses aren't needed again: the list of a broadcast of many hours stays small.
        list = next.copy(pieces = next.pieces.map { if (it.url.isEmpty()) it else it.copy(url = "", key = null, iv = null) })
    }

    /** How much of it plays, of the pieces that came. */
    @Synchronized
    fun recordedMs(): Long {
        reach(recorded ?: return 0)
        return reachedMs
    }

    // ---- for putting together ------------------------------------------------------------------

    /** The file read from where it is, in blocks, when it isn't here. */
    fun blocks(scope: CoroutineScope): Blocks? {
        if (!file || whole.exists() || !wanted.part) return null
        val k = work.kept(i)
        if (!k.resumable || k.size <= 0) return null
        val ahead = (kit.connections - 1).coerceIn(1, 4)
        return Blocks(k.size, dir, scope, { from, to, f -> pieces(cleaned = false).one(Piece(src.url, from, to), f) }, ahead = ahead)
    }

    /** What it is by its first bytes. */
    fun kind(): Kind = kindOf(FilesReel(files().take(1)))

    /** Its pieces that came, in order. */
    fun files(): List<File> = if (file) listOf(whole) else recorded?.pieces.orEmpty().indices.map { pieces.file(it.toLong()) }.filter { it.exists() }

    /** Its stretches, each by its place among the stream's breaks. */
    fun stretches(blocks: Blocks?): Map<Pair<Int, Int>, Stretch> {
        if (file) {
            val reel = blocks ?: FilesReel(listOf(whole))
            return mapOf((0 to 0) to Stretch(reel, kindOf(reel)))
        }
        val out = LinkedHashMap<Pair<Int, Int>, MutableList<Pair<Piece, File>>>()
        var group = -1
        var start = -2
        var nth = 0
        recorded?.pieces?.forEachIndexed { n, p ->
            val f = pieces.file(n.toLong())
            if (!f.exists() || f.length() == 0L) return@forEachIndexed
            if (p.group != group) nth = 0 else if (p.start != start) nth++
            group = p.group
            start = p.start
            out.getOrPut(group to nth) { mutableListOf() } += p to f
        }
        return out.mapValues { (_, all) ->
            val s = all.first().first.start
            val reel = FilesReel(listOfNotNull(if (s >= 0) pieces.startFile(s) else null) + all.map { it.second })
            val kind = kindOf(reel)
            // A packed sound's samples count from nothing: where they belong is in its first tag.
            val packed = kind == Kind.ADTS || kind == Kind.MP3 || kind == Kind.AC3
            val clock = if (packed) Content.clockOf(head(FilesReel(listOf(all.first().second)))).coerceAtLeast(0) * 1_000_000 / 90_000 else 0
            Stretch(reel, kind, all.sumOf { it.first.ms }, clock)
        }
    }

    private fun head(r: Reel): ByteArray = r.open(0).use { s ->
        val b = ByteArray(8 * 1024)
        var n = 0
        while (n < b.size) {
            val k = s.read(b, n, b.size - n)
            if (k < 0) break
            n += k
        }
        b.copyOf(n)
    }

    private fun kindOf(r: Reel): Kind = Content.kindOf(head(r))

    companion object {
        /** An address a site no longer answers (or answers with a page) is looked up again; the rest is told. */
        fun halted(p: Problem): IOException = when (p) {
            Problem.DENIED, Problem.WEB_PAGE -> Refused(403)
            Problem.GONE -> Refused(404)
            else -> Halted(p)
        }
    }
}

/** A stream's own file in the work folder: DDM's own storage, where nothing but room can be missing. */
internal class WorkFiles(private val to: File, private val minFree: Long) : DownloadFiles {
    private val part = File(to.path + Work.PART)

    override fun partFile(dir: File, name: String) = part
    override fun partExists(item: DownloadEntity) = part.exists()
    override fun reachable(item: DownloadEntity) = true

    override fun openPart(item: DownloadEntity, fresh: Boolean, inUse: Set<String>): Pair<DownloadEntity, DownloadFiles.Part> {
        to.parentFile?.mkdirs()
        if (fresh) part.delete()
        val raf = RandomAccessFile(part, "rw")
        return item to DownloadFiles.Part(raf.channel, raf, raf.fd)
    }

    override fun deletePart(item: DownloadEntity) {
        part.delete()
    }

    override fun reserve(item: DownloadEntity, part: DownloadFiles.Part, size: Long, done: Long) {
        val free = to.parentFile?.usableSpace ?: return
        if (size > 0 && size - done + minFree > free) throw DownloadFiles.NoRoom(false, "needs ${size - done}, $free free")
    }

    override fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String?) = name

    override suspend fun finish(item: DownloadEntity, inUse: Set<String>): DownloadFiles.Saved {
        to.delete()
        if (!part.renameTo(to)) throw IOException("the work folder takes no file")
        return DownloadFiles.Saved(to, Uri.fromFile(to), to.name)
    }
}

/** A video's streams as the joiner takes them; what isn't here yet is read from its site as it is needed. */
internal class Parts(scope: CoroutineScope, private val streams: List<Stream>, private val wanted: Wanted) {
    private val blocks = streams.map { it.blocks(scope) }

    /** Its bytes still come while it is put together. */
    val remote: Boolean = blocks.any { it != null }

    fun bytes(): Long = blocks.sumOf { it?.bytes?.get() ?: 0 } + streams.withIndex().sumOf { (i, s) -> if (blocks[i] == null) s.bytes() else 0 }

    val fromUs = wanted.from * 1000
    val toUs = wanted.to * 1000

    fun strands(): List<Strand> {
        val each = streams.mapIndexed { i, s -> s.stretches(blocks[i]) }
        val places = each.flatMap { it.keys }.distinct().sortedWith(compareBy({ it.first }, { it.second }))
        if (places.isEmpty()) throw NotMedia("nothing came of it")
        val only = streams.size == 1
        return streams.mapIndexed { i, s ->
            val file = s.src.way == Source.FILE
            Strand(
                places.map { each[i][it] }, picture = only || s.src.role != Source.SOUND, sound = only || s.src.role != Source.PICTURE,
                clock = wanted.part && file, startUs = if (file) 0 else (s.recorded?.at ?: 0) * 1000,
            )
        }
    }
}
