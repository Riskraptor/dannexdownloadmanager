package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.remote.OutboxItem
import ke.co.kavangi.dannex.remote.SentInfo
import ke.co.kavangi.dannex.remote.Target
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * What the paired computers send this phone, each item taken once, however often it is heard of.
 *
 * A computer offers a send in two lists: its outbox (`GET /api/outbox`, heard of by its event and
 * by the poll every 15 s) and, for a file, the older Send to → Phone list in its downloads' list
 * (`sent`, for its web page), under the same id. An item is the same item in both, so a file
 * already here (or on its way) from one is never saved again from the other. And an outbox item
 * taken once (a file saved, a link handed to the downloads, a file removed before it was saved) is
 * kept in [Book.taken] while the computer still lists it: when its "received" didn't reach the
 * computer, the next look says it again rather than taking the item a second time.
 */
class Intake(
    private val book: Book,
    private val hands: Hands,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    /** What the phone has of the computers' sends. */
    interface Book {
        /** This phone's download of item [id] from computer [computer] (from either list), or null. */
        suspend fun download(computer: String, id: String): DownloadState?

        /** The outbox items taken from computer [computer], with when. */
        suspend fun taken(computer: String): Map<String, Long>

        suspend fun take(computer: String, id: String, at: Long)

        suspend fun forget(computer: String, id: String)
    }

    /** What taking an item does. */
    interface Hands {
        /** Save outbox file [o] on the phone (a download of the computer's `/api/outbox/{id}`). */
        suspend fun saveFile(c: ComputerEntity, t: Target, o: OutboxItem)

        /** Download link [url] the computer sent, on the phone. */
        suspend fun downloadLink(c: ComputerEntity, o: OutboxItem, url: String)

        /** Save file [s] the computer offered in its Send to → Phone list. */
        suspend fun saveSent(c: ComputerEntity, t: Target, s: SentInfo)

        /** Tell computer [computer] that outbox item [id] is here (or was dismissed). */
        suspend fun received(computer: String, id: String)
    }

    // The outbox heard of twice at once (its event and the poll), and both lists: one at a time.
    private val lock = Mutex()

    /** Computer [c]'s whole outbox, as it listed it just now ([items] may be empty). */
    suspend fun outbox(c: ComputerEntity, t: Target, items: List<OutboxItem>): Int = lock.withLock {
        val computer = c.caSha256
        val now = clock()
        val taken = book.taken(computer)
        var added = 0
        for (o in items) {
            val state = book.download(computer, o.id)
            if (o.id in taken || state != null) {
                // Here already, or on its way. Its "received" said again when it is done (saved,
                // handed to the downloads, removed by the person); a download still going says it
                // when it is saved.
                if (o.id !in taken) book.take(computer, o.id, now)
                if (state == null || state == DownloadState.DONE) hands.received(computer, o.id)
                continue
            }
            if (o.isLink) {
                val url = o.url ?: continue
                hands.downloadLink(c, o, url)
                book.take(computer, o.id, now)
                hands.received(computer, o.id)
            } else {
                hands.saveFile(c, t, o)
                book.take(computer, o.id, now)
            }
            added++
        }
        // What the computer no longer lists, it has heard was received: forgotten (a little later,
        // for a list asked before it heard), so a send it makes again is taken again.
        val listed = items.mapTo(HashSet()) { it.id }
        for ((id, at) in taken) if (id !in listed && now - at > FORGET_AFTER_MS) book.forget(computer, id)
        added
    }

    /**
     * Computer [c]'s Send to → Phone list (a DDM without an outbox). A file taken from it is kept
     * in [Book.taken] too, so one removed by the person before it was saved isn't taken again
     * while the computer still lists it (its "done" may not have reached it); forgotten once the
     * computer stops listing it.
     */
    suspend fun sent(c: ComputerEntity, t: Target, sent: List<SentInfo>): Int = lock.withLock {
        val computer = c.caSha256
        val now = clock()
        val taken = book.taken(computer)
        var added = 0
        for (s in sent) {
            if (s.id in taken) continue
            if (book.download(computer, s.id) != null) {
                book.take(computer, s.id, now)
                continue
            }
            hands.saveSent(c, t, s)
            book.take(computer, s.id, now)
            added++
        }
        val listed = sent.mapTo(HashSet()) { it.id }
        for ((id, at) in taken) if (id !in listed && now - at > FORGET_AFTER_MS) book.forget(computer, id)
        added
    }

    companion object {
        /** How long an item the computer stopped listing is still remembered as taken. */
        const val FORGET_AFTER_MS = 60_000L
    }
}
