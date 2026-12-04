package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.remote.OutboxItem
import ke.co.kavangi.dannex.remote.SentInfo
import ke.co.kavangi.dannex.remote.Target
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Send to → Phone saved once: a file the computer lists in its outbox and in its downloads'
 * `sent` (one id in both, as DDM 2.2 does), an outbox heard of by its event and by the poll at
 * once, a link whose "received" didn't reach the computer.
 */
class IntakeTest {
    private val pc = ComputerEntity(
        caSha256 = "ca", name = "Desk", host = "192.168.1.5", port = 9443, caDer = ByteArray(0),
        deviceId = "phone", tokenCipher = "", tokenIv = "", pairedAt = 0, lastSeen = 0,
    )
    private val target = Target("192.168.1.5", 9443, ByteArray(0), "ca", "token")
    private var now = 1_000_000L

    /** The phone's downloads and its record of what it took, in memory. */
    private val rows = ConcurrentHashMap<String, DownloadState>()
    private val taken = ConcurrentHashMap<String, Long>()
    private val files = CopyOnWriteArrayList<String>()
    private val links = CopyOnWriteArrayList<String>()
    private val sents = CopyOnWriteArrayList<String>()
    private val acks = CopyOnWriteArrayList<String>()

    private val intake = Intake(
        book = object : Intake.Book {
            override suspend fun download(computer: String, id: String) = rows[id]
            override suspend fun taken(computer: String) = HashMap(taken)
            override suspend fun take(computer: String, id: String, at: Long) {
                taken.putIfAbsent(id, at)
            }
            override suspend fun forget(computer: String, id: String) {
                taken.remove(id)
            }
        },
        hands = object : Intake.Hands {
            override suspend fun saveFile(c: ComputerEntity, t: Target, o: OutboxItem) {
                delay(20) // a database insert takes a moment: a second look meanwhile must wait
                files += o.id
                rows[o.id] = DownloadState.QUEUED
            }
            override suspend fun downloadLink(c: ComputerEntity, o: OutboxItem, url: String) {
                links += url // a download of its own, which knows nothing of the outbox
            }
            override suspend fun saveSent(c: ComputerEntity, t: Target, s: SentInfo) {
                sents += s.id
                rows[s.id] = DownloadState.QUEUED
            }
            override suspend fun received(computer: String, id: String) {
                acks += id // the computer may not hear it: it lists the item again
            }
        },
        clock = { now },
    )

    private fun file(id: String) = OutboxItem(id, "clip-$id.mp4", 1000, "video/mp4", "file", null)
    private fun link(id: String) = OutboxItem(id, "page", -1, null, "link", "https://example.com/$id.zip")
    private fun sent(id: String) = SentInfo(id, "clip-$id.mp4", 1000, "get/$id/key/clip-$id.mp4")

    @Test
    fun an_item_heard_twice_at_once_is_saved_once() = runBlocking {
        // The outbox's event and the poll's answer, both at the same moment.
        listOf(
            async(Dispatchers.Default) { intake.outbox(pc, target, listOf(file("a1"))) },
            async(Dispatchers.Default) { intake.outbox(pc, target, listOf(file("a1"))) },
        ).awaitAll()
        // And again at the next poll, while it downloads.
        intake.outbox(pc, target, listOf(file("a1")))
        assertEquals(listOf("a1"), files)
        assertEquals("not received until it is saved", emptyList<String>(), acks)
    }

    @Test
    fun a_link_is_not_added_again_when_its_received_was_lost() = runBlocking {
        repeat(3) { intake.outbox(pc, target, listOf(link("l1"))) }
        assertEquals(listOf("https://example.com/l1.zip"), links)
        // Said again at each look, until the computer stops listing it.
        assertEquals(listOf("l1", "l1", "l1"), acks)
    }

    @Test
    fun the_same_send_in_both_lists_is_saved_once() = runBlocking {
        // Its downloads' list first (the poll asks it before the outbox), then the outbox.
        intake.sent(pc, target, listOf(sent("s1")))
        intake.outbox(pc, target, listOf(file("s1")))
        // The outbox first, then the list.
        intake.outbox(pc, target, listOf(file("s2")))
        intake.sent(pc, target, listOf(sent("s2")))
        assertEquals(listOf("s1"), sents)
        assertEquals(listOf("s2"), files)
    }

    @Test
    fun a_saved_file_still_listed_is_said_received_again_not_saved_again() = runBlocking {
        intake.outbox(pc, target, listOf(file("f1")))
        rows["f1"] = DownloadState.DONE // saved; its "received" lost on the way
        intake.outbox(pc, target, listOf(file("f1")))
        // The person clears the finished downloads: still not saved again.
        rows.remove("f1")
        intake.outbox(pc, target, listOf(file("f1")))
        assertEquals(listOf("f1"), files)
        assertEquals(listOf("f1", "f1"), acks)
    }

    @Test
    fun a_send_made_again_after_it_was_received_is_taken_again() = runBlocking {
        intake.outbox(pc, target, listOf(link("l2")))
        // The computer heard: it no longer lists it; a little later it is forgotten.
        now += Intake.FORGET_AFTER_MS + 1
        intake.outbox(pc, target, emptyList())
        // "Send again" on the computer: the same id, offered anew.
        intake.outbox(pc, target, listOf(link("l2")))
        assertEquals(2, links.size)
    }

    @Test
    fun a_list_asked_before_the_computer_heard_does_not_bring_it_back() = runBlocking {
        intake.outbox(pc, target, listOf(link("l3")))
        intake.outbox(pc, target, emptyList()) // heard
        intake.outbox(pc, target, listOf(link("l3"))) // an older answer, come late
        assertEquals(1, links.size)
    }
}
