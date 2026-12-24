package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.downloads.DownloadFiles
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.OwnTransfers
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.Transfer
import ke.co.kavangi.dannex.downloads.TransferKit
import ke.co.kavangi.dannex.naming.MediaKinds
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.Collections
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Videos' downloads: their streams fetched side by side (each resumable to the byte or the
 * piece), shown as one, put together at the end into one file that is saved as any other.
 * Addresses that ran out are looked up again on the video's page, and what came before is kept.
 */
class VideoTransfers(
    private val works: Works,
    /** The streams of a row, looked up now. */
    private val look: suspend (PageRef, Wanted, String) -> Plan,
    /** The plan made a moment ago, when the row was added. */
    private val ready: (String) -> Plan? = { null },
    /** The downloads there are (the folders of others are old). */
    private val alive: suspend () -> Set<Long>? = { null },
    private val able: () -> Boolean = { true },
) : OwnTransfers {
    override val looks: Boolean get() = able()

    private val swept = AtomicBoolean(false)

    /** Live recordings running, and those asked to end. */
    private val recording: MutableSet<Long> = Collections.newSetFromMap(ConcurrentHashMap())
    private val ending: MutableSet<Long> = Collections.newSetFromMap(ConcurrentHashMap())

    override fun finish(id: Long): Boolean {
        if (id !in recording) return false
        ending += id
        return true
    }

    override fun forget(item: DownloadEntity) = works.drop(item.id)

    override suspend fun run(item: DownloadEntity, kit: TransferKit): Transfer.Outcome = withContext(Dispatchers.IO) {
        if (swept.compareAndSet(false, true)) runCatching { alive()?.let { works.sweep(it + item.id) } }
        val wanted = Wanted.of(item.media) ?: return@withContext Transfer.Outcome.Failed(Problem.SERVER, item)
        val one = One(item, wanted, kit, works.of(item.id))
        fun failed(p: Problem) = Transfer.Outcome.Failed(p, one.row)
        try {
            Transfer.Outcome.Done(one.run())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Join.Stopped) {
            currentCoroutineContext().ensureActive()
            failed(Problem.NETWORK)
        } catch (e: Halted) {
            failed(e.problem)
        } catch (e: LookFailed) {
            failed(problemOf(e.why))
        } catch (e: ProtectedMedia) {
            failed(Problem.PROTECTED)
        } catch (e: CantJoin) {
            failed(Problem.NO_JOIN)
        } catch (e: NotMedia) {
            // What came is no video: fetched anew the next time.
            one.work.dropStreams()
            failed(Problem.NO_JOIN)
        } catch (e: DownloadFiles.NoRoom) {
            failed(if (e.tooBig) Problem.TOO_BIG else Problem.DISK_FULL)
        } catch (e: NotSaved) {
            failed(Problem.STORAGE)
        } catch (e: Refused) {
            failed(Problem.ofStatus(e.status))
        } catch (e: IOException) {
            // Its requests ended because it was stopped: no failure.
            currentCoroutineContext().ensureActive()
            failed(Problem.NETWORK)
        } catch (e: IllegalArgumentException) {
            // An address no request can be made of.
            failed(Problem.SERVER)
        } catch (e: OutOfMemoryError) {
            // A video of many hours put together on a phone with little memory.
            failed(Problem.NO_JOIN)
        } finally {
            recording -= item.id
            ending -= item.id
        }
    }

    /** One video being saved. */
    private inner class One(private val start: DownloadEntity, private var wanted: Wanted, private val kit: TransferKit, val work: Work) {
        var row = start
        private val address = VideoDesk.plain(start.url)
        private val page = PageRef(
            start.page ?: address, start.title, start.cookies?.takeIf { wanted.signedIn || wanted.found != null }, start.userAgent, start.referer?.takeIf { it != start.page }, wanted.privately,
        )

        /** How much was here when its addresses were last looked up: refused again with nothing new since, they aren't looked up forever. */
        private var atLook = -1L

        suspend fun run(): DownloadEntity {
            var plan = work.plan ?: ready(row.url) ?: lookUp()
            if (work.plan == null) {
                // What it turned out to be: a broadcast, or one that is over and now a video like others.
                if (plan.live != wanted.live) now(wanted.copy(live = plan.live))
                work.plan = plan
            }
            while (true) {
                currentCoroutineContext().ensureActive()
                named(plan.ext, sizeOf(plan))
                try {
                    subtitles(plan)
                    return if (plan.whole) whole(plan) else made(plan)
                } catch (e: Refused) {
                    val here = have(plan)
                    if (wanted.live && here > 0) {
                        // A broadcast whose addresses went: it is over, unless its page still shows it.
                        val next = if (atLook == here || wanted.stopped) null else runCatching { lookUp() }.onFailure { currentCoroutineContext().ensureActive() }.getOrNull()
                        atLook = here
                        if (next == null || !next.live || next.sources.size != plan.sources.size) {
                            now(wanted.copy(stopped = true))
                        } else {
                            plan = next
                            work.plan = next
                        }
                        continue
                    }
                    if (atLook == here) throw e
                    atLook = here
                    val next = lookUp()
                    renew(plan, next)
                    plan = next
                    work.plan = next
                }
            }
        }

        private fun have(plan: Plan) = if (plan.whole) row.done else work.size()

        private suspend fun lookUp(): Plan {
            kit.report(Live(row.done, row.size, 0, 0, step = Live.Step.LOOKING))
            return look(page, wanted, address)
        }

        private suspend fun now(w: Wanted) {
            wanted = w
            row = row.copy(media = w.encode())
            kit.persist(row)
        }

        /** What came of the streams that are the same in [b] stays; of the others it goes. */
        private fun renew(a: Plan, b: Plan) {
            if (a.whole && b.whole) {
                if (!Planner.same(a.sources[0], b.sources[0])) anew()
                return
            }
            if (a.whole != b.whole) {
                anew()
                work.dropStreams()
                return
            }
            for (i in a.sources.indices) {
                if (b.sources.getOrNull(i)?.let { Planner.same(a.sources[i], it) } == true) work.renew(i) else work.drop(i)
            }
        }

        private fun anew() {
            row = row.copy(segments = "[]", done = 0, resumable = false, validator = null)
        }

        private fun sizeOf(plan: Plan): Long = if (wanted.live) 0 else if (wanted.part) Planner.partOf(plan.size, plan.seconds, wanted.from, wanted.to) else plan.size

        /** The row's file name with the ending of what it becomes, and its size while no better one is known. */
        private suspend fun named(ext: String, size: Long) {
            val old = row.fileName.substringAfterLast('.', "")
            var next = row
            if (!old.equals(ext, true) && ext.isNotEmpty()) {
                val stem = if (MediaKinds.isPlayable(row.fileName)) row.fileName.substringBeforeLast('.') else row.fileName
                val name = kit.storage.uniqueName(File(row.dir), "$stem.$ext", kit.inUse(row.dir) - row.fileName.lowercase())
                kit.storage.deletePart(row)
                next = next.copy(fileName = name, partUri = null, segments = "[]", done = if (row.segments == "[]") row.done else 0, resumable = false)
            }
            if (next.size <= 0 && size > 0) next = next.copy(size = size)
            if (next != row) {
                row = next
                kit.persist(row)
            }
        }

        // ---- one file, saved as it is --------------------------------------------------------

        private suspend fun whole(plan: Plan): DownloadEntity {
            val src = plan.sources[0]
            fun back(d: DownloadEntity) = d.copy(url = row.url, finalUrl = null, referer = row.referer, cookies = row.cookies, userAgent = row.userAgent, media = row.media, page = row.page)
            val asking = asking(src)
            val t = Transfer(
                headers = asking.clean, http = kit.http, limiter = kit.limiter, storage = kit.storage, userAgent = asking.userAgent, connections = kit.connections, inUse = kit.inUse,
                report = kit.report, moves = kit.moves, allowed = kit.allowed, keepName = true, rangeMax = src.chunk,
                persist = {
                    row = back(it)
                    kit.persist(row)
                },
            )
            return when (val o = t.run(row.copy(url = src.url, finalUrl = null, referer = asking.referer, cookies = src.cookies, userAgent = asking.userAgent))) {
                is Transfer.Outcome.Done -> finished(plan, back(o.item))
                is Transfer.Outcome.Failed -> {
                    row = back(o.item)
                    throw Stream.halted(o.problem)
                }
            }
        }

        private fun asking(src: Source): Asking {
            fun named(k: String) = src.headers.entries.firstOrNull { it.key.equals(k, true) }?.value
            return Asking(named("User-Agent") ?: row.userAgent ?: kit.userAgent, src.headers.filterKeys { !it.equals("User-Agent", true) }, src.cookies, null, src.url)
        }

        // ---- streams fetched, then put together ----------------------------------------------

        private suspend fun made(plan: Plan): DownloadEntity {
            val streams = plan.sources.mapIndexed { i, src -> Stream(i, src, asking(src), work, wanted, kit) }
            if (!(wanted.live && wanted.stopped)) {
                fits(plan)
                val meter = Meter(streams, wanted, sizeOf(plan), kit) { done, size ->
                    row = row.copy(done = done, size = if (wanted.live) -1 else if (size > 0) size else row.size)
                    kit.persist(row)
                }
                if (wanted.live) recording += row.id
                meter.during {
                    if (wanted.live) {
                        Recorder(streams, kit, { works.room }) { row.id in ending }.run()
                    } else if (kit.connections <= 1 || streams.size == 1) {
                        for (s in streams) s.fetch(kit.connections)
                    } else {
                        val share = shares(plan, kit.connections)
                        streams.forEachIndexed { i, s -> launch { s.fetch(share[i]) } }
                    }
                }
                // A recording that is over stays so, whatever happens while it is put together.
                if (wanted.live) now(wanted.copy(stopped = true))
            }
            return join(plan, streams)
        }

        /** Its streams and then the file made of them: for a moment both have to fit, where they go to the same disk. */
        private fun fits(plan: Plan) {
            if (plan.size <= 0 || wanted.part || wanted.live) return
            val free = works.room
            if (free < 0) return
            val here = runCatching { File(row.dir).totalSpace == work.dir.totalSpace }.getOrDefault(true)
            val needed = plan.size * (if (here) 2 else 1) - work.size() + kit.minFree
            if (needed > free) throw DownloadFiles.NoRoom(false, "needs $needed, $free free")
        }

        private suspend fun join(plan: Plan, streams: List<Stream>): DownloadEntity = withContext(Dispatchers.IO) {
            val got = streams.sumOf { it.bytes() }
            val parts = Parts(this, streams, wanted)
            kit.report(Live(if (parts.remote) parts.bytes() else got, if (parts.remote) row.size else got, 0, 0, step = Live.Step.JOINING))
            val stopped = { !isActive }
            val ask = Join.Ask(
                parts.strands(), soundOnly = wanted.kind == Wanted.SOUND, fromUs = parts.fromUs, toUs = parts.toUs, stopped = stopped,
                report = { if (parts.remote) kit.report(Live(parts.bytes(), maxOf(row.size, parts.bytes()), 0, 1, step = Live.Step.JOINING)) },
            )
            // A broadcast's own packets whose kinds no other file holds stay as they came.
            val loose = streams.singleOrNull()?.takeIf { !parts.remote && !wanted.part && wanted.kind == Wanted.VIDEO && it.kind() == Kind.TS }
            val container = try {
                Join.look(ask)
            } catch (e: CantJoin) {
                if (loose == null) throw e
                Container.TS
            }
            named(container.ext, 0)
            val (opened, part) = Join.onDisk { kit.storage.openPart(row, fresh = true) }
            row = opened.copy(segments = "[]")
            kit.persist(row)
            part.use { p ->
                if (!parts.remote && got > 0 && !wanted.part) {
                    // Room looked for where it goes, before a byte is written; its size is known only at the end.
                    Join.onDisk {
                        kit.storage.reserve(row, p, got, 0)
                        p.channel.truncate(0)
                        p.channel.position(0)
                    }
                }
                if (container == Container.TS) Join.append(loose!!.files(), p.channel, stopped) else Join.write(ask, p.channel)
                Join.onDisk { p.channel.force(true) }
            }
            currentCoroutineContext().ensureActive()
            // What was read ahead of the part's end isn't waited for.
            currentCoroutineContext().cancelChildren()
            kit.report(Live(got, got, 0, 0, finishing = true))
            val saved = Join.onDisk { kit.storage.finish(row, kit.inUse(row.dir) - row.fileName.lowercase()) }
            val length = saved.file?.length()?.takeIf { it > 0 } ?: got
            finished(
                plan,
                row.copy(
                    fileName = saved.name, size = length, done = length, segments = "[]", contentUri = saved.uri.toString(), finishedAt = System.currentTimeMillis(),
                    dir = saved.file?.parent ?: row.dir, partUri = null, destDir = null, mime = MediaKinds.mimeOf(saved.name),
                ),
            )
        }

        // ---- subtitles -------------------------------------------------------------------------

        /** The subtitles chosen, fetched before their video ends; one that can't be had doesn't hold it back. */
        private suspend fun subtitles(plan: Plan) {
            for (s in plan.subtitles) {
                val file = work.subtitles(s.code)
                if (file.exists()) continue
                val asking = Asking(row.userAgent ?: kit.userAgent, s.headers, s.cookies, null, s.url)
                val text = try {
                    SubtitleText.of(kit.http, asking, s.url)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: IOException) {
                    currentCoroutineContext().ensureActive()
                    continue
                }
                Subtitles.srt(text, wanted.from, wanted.to)?.let { runCatching { file.writeText(it) } }
            }
        }

        /** [done], with its subtitles beside it under its name; the work folder goes. */
        private suspend fun finished(plan: Plan, done: DownloadEntity): DownloadEntity {
            // From a private tab: where it was found isn't kept once it is here.
            row = if (wanted.privately) done.copy(title = null, page = null, referer = null, cookies = null) else done
            for (s in plan.subtitles) {
                val file = work.subtitles(s.code).takeIf { it.exists() } ?: continue
                val bytes = file.readBytes()
                val stem = done.fileName.substringBeforeLast('.')
                // Where the video went, in its name: an older file of that name is an older save's.
                val beside = start.copy(
                    fileName = "$stem.${s.code}.srt", partUri = null, segments = "[]", size = bytes.size.toLong(), done = 0, mime = MediaKinds.mimeOf("a.srt"), contentUri = null, replace = true,
                )
                runCatching {
                    val (opened, part) = kit.storage.openPart(beside, fresh = true)
                    part.use { p ->
                        val b = java.nio.ByteBuffer.wrap(bytes)
                        while (b.hasRemaining()) p.channel.write(b)
                        p.channel.force(true)
                    }
                    kit.storage.finish(opened, emptySet())
                }
            }
            work.delete()
            return row
        }
    }

    companion object {
        /** How many connections each stream gets: the sound, a tenth of the bytes, one or two. */
        internal fun shares(plan: Plan, connections: Int): List<Int> {
            if (plan.sources.size < 2) return listOf(connections)
            val sound = if (connections >= 6) 2 else 1
            return plan.sources.map { if (it.role == Source.SOUND) sound else (connections - sound).coerceAtLeast(1) }
        }

        internal fun problemOf(w: Why): Problem = when (w) {
            Why.NETWORK, Why.SLOW -> Problem.NETWORK
            Why.SIGN_IN -> Problem.SIGN_IN
            Why.BLOCKED -> Problem.SITE_BUSY
            Why.PROTECTED -> Problem.PROTECTED
            Why.CANT_JOIN -> Problem.NO_JOIN
            Why.ROOM -> Problem.DISK_FULL
            Why.GONE, Why.COUNTRY, Why.NOT_YET, Why.NONE, Why.TOOLS, Why.OTHER -> Problem.NO_VIDEO
        }
    }
}
