package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.TakenEntity
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.remote.OutboxItem
import ke.co.kavangi.dannex.remote.SentInfo
import ke.co.kavangi.dannex.remote.Target

/**
 * Files the paired computers give this phone: what a computer sends (its outbox, or the older
 * Send to → Phone list), each taken once ([Intake]); and a computer's finished download saved
 * from its list here (`GET /api/file/{id}`, resumed with ranges as any download).
 *
 * Each is saved at once, or waits for Save when Settings → Computers says so (every file, or
 * those over a size): the row and a notification say it waits, Save starts it.
 */
internal class Receiving(private val d: Downloads) {

    private val intake = Intake(
        book = object : Intake.Book {
            override suspend fun download(computer: String, id: String) = d.dao.findFrom(computer, id)?.state

            override suspend fun taken(computer: String) = d.takenDao.of(computer).associate { it.item to it.at }

            override suspend fun take(computer: String, id: String, at: Long) = d.takenDao.add(TakenEntity(computer, id, at))

            override suspend fun forget(computer: String, id: String) = d.takenDao.forget(computer, id)
        },
        hands = object : Intake.Hands {
            override suspend fun saveFile(c: ComputerEntity, t: Target, o: OutboxItem) {
                save(c, t.baseUrl + "/api/outbox/" + o.id, o.name, o.size, o.mime, outboxId = o.id, sub = o.folder)
            }

            override suspend fun downloadLink(c: ComputerEntity, o: OutboxItem, url: String) {
                d.add(url, title = o.name.takeIf { it.isNotBlank() })
            }

            override suspend fun saveSent(c: ComputerEntity, t: Target, s: SentInfo) {
                val url = if (s.url.startsWith("http")) s.url else t.baseUrl + (if (s.url.startsWith('/')) s.url else "/${s.url}")
                save(c, url, s.name, s.size.takeIf { it > 0 }, null, sentId = s.id)
            }

            override suspend fun received(computer: String, id: String) {
                runCatching<Unit> { d.computers().outboxDone(computer, id) }
            }
        },
    )

    suspend fun outbox(c: ComputerEntity, t: Target, items: List<OutboxItem>) {
        if (intake.outbox(c, t, items) > 0) d.poke()
    }

    suspend fun sent(c: ComputerEntity, t: Target, sent: List<SentInfo>) {
        if (intake.sent(c, t, sent) > 0) d.poke()
    }

    /**
     * Computer [c]'s finished download [id] saved on the phone: the same file asked twice is the
     * same download (resumed, never a second copy).
     */
    suspend fun fromComputer(c: ComputerEntity, id: Long, name: String, size: Long?): Added {
        val key = "$FILE$id"
        d.dao.findFrom(c.caSha256, key)?.let { e ->
            if (e.state == DownloadState.PAUSED || e.state == DownloadState.ERROR) d.resume(e.id)
            return Added.Existing(e.id)
        }
        val t = d.computers().target(c)
        val row = save(c, t.baseUrl + "/api/file/$id", name, size, null, sentId = key, asked = true)
        return Added.New(row)
    }

    /** A download of [url] from computer [c], into the received files' folder ([sub] inside it). */
    private suspend fun save(
        c: ComputerEntity,
        url: String,
        name: String,
        size: Long?,
        mime: String?,
        outboxId: String? = null,
        sentId: String? = null,
        sub: String? = null,
        asked: Boolean = false,
    ): Long {
        val s = d.settings.value
        val clean = Naming.sanitize(name)
        val folder = d.storage.folder(s, clean, received = true, sub = sub)
        val unique = d.storage.uniqueName(folder.dir, clean, d.dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet())
        val waits = !asked && needsOk(s, size)
        val id = d.dao.insert(
            DownloadEntity(
                url = url, fileName = unique, dir = folder.dir.path, treeUri = folder.treeUri, destDir = folder.dest?.path,
                size = size ?: -1, computerId = c.caSha256, outboxId = outboxId, sentId = sentId, mime = mime,
                subfolder = Storage.cleanSub(sub),
                state = if (waits) DownloadState.PAUSED else DownloadState.QUEUED,
                error = if (waits) CONFIRM else null,
            ),
        )
        if (waits) d.notices.askToSave(id, unique, c.name, size) else d.notices.receiving(id, unique, c.name)
        return id
    }

    /** A dismissed send isn't taken again; the computer hears it was dealt with. */
    suspend fun dismissed(e: DownloadEntity) {
        val computer = e.computerId ?: return
        if (e.state == DownloadState.DONE) return
        val sent = e.sentId
        if (sent != null && !sent.startsWith(FILE)) {
            d.takenDao.add(TakenEntity(computer, sent, System.currentTimeMillis()))
            runCatching<Unit> { d.computers().sentDone(computer, sent) }
        }
        val outbox = e.outboxId
        if (outbox != null) {
            // Dismissed: not taken again while the computer still lists it (its answer may be lost).
            d.takenDao.add(TakenEntity(computer, outbox, System.currentTimeMillis()))
            runCatching<Unit> { d.computers().outboxDone(computer, outbox) }
        }
    }

    companion object {
        /** A computer's download saved from its list: its `sentId` is `file:<its id>`. */
        const val FILE = "file:"

        /** A received file waiting for Save (its row's `error`). */
        const val CONFIRM = "confirm"

        /** Whether a file of [size] bytes a computer sends waits for Save under [s]. */
        fun needsOk(s: Settings, size: Long?): Boolean =
            !s.autoReceive || (s.receiveAskMb > 0 && size != null && size > s.receiveAskMb * Rules.MB)
    }
}
