package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A post shared to a computer, followed until its DDM says what it found (or let go). */
@OptIn(ExperimentalCoroutinesApi::class)
class PostLooksTest {
    private val share = ShareBody(title = "A trip", url = "https://www.facebook.com/someone/posts/1")
    private val pace = PostLooks.Pace(firstMs = 1_000, laterMs = 5_000, fastForMs = 60_000, giveUpMs = 600_000)

    /** The phone's side, its computer answering [answer] each time it is asked. */
    private class Phone(scope: TestScope, pace: PostLooks.Pace, var answer: (look: String) -> RemoteResult<PostLook>) {
        var asked = 0
        val told = MutableSharedFlow<Pair<String, PostLook>>(extraBufferCapacity = 8)
        val ended = mutableListOf<PostLooks.Followed>()
        val dropped = mutableListOf<PostLooks.Followed>()
        val looks = PostLooks(
            scope.backgroundScope,
            ask = { _, look -> asked++; answer(look) },
            told = told,
            onEnded = { ended += it },
            pace = pace,
            onDropped = { dropped += it },
            now = { scope.testScheduler.currentTime },
        )
    }

    private fun looking(look: String): RemoteResult<PostLook> = RemoteResult.Ok(PostLook(look = look))

    @Test
    fun what_the_computer_found_ends_it_once() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "L1", share)
        runCurrent()
        assertFalse(p.looks.followed.value.getValue("L1").ended)
        advanceTimeBy(1_001)
        assertEquals("asked after a moment, still looking", 1, p.asked)
        p.answer = { RemoteResult.Ok(PostLook(look = it, state = PostState.FOUND, items = 3, photos = 2, videos = 1, started = true)) }
        advanceTimeBy(1_000)
        val f = p.looks.followed.value.getValue("L1")
        assertTrue(f.ended)
        assertEquals(3, f.answer.items)
        assertEquals("Office PC", f.name)
        assertEquals(share.url, f.link)
        assertEquals("said once, in a notification (no screen shows it)", listOf(f), p.ended)
        advanceTimeBy(120_000)
        assertEquals("not asked again once ended", 2, p.asked)
        // A late event (or a second answer) changes nothing: the first answer stays.
        p.told.emit("pc" to PostLook(look = "L1", state = PostState.FAILED, reason = PostReason.ERROR))
        runCurrent()
        assertEquals(PostState.FOUND, p.looks.followed.value.getValue("L1").answer.state)
        assertEquals(1, p.ended.size)
    }

    @Test
    fun what_was_found_first_shows_at_once_and_the_whole_post_ends_it() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "L9", share)
        runCurrent()
        p.told.emit("pc" to PostLook(look = "L9", state = PostState.FOUND, items = 2, photos = 2, started = true, more = true))
        runCurrent()
        val first = p.looks.followed.value.getValue("L9")
        assertFalse("more to come: not ended", first.ended)
        assertEquals(2, first.answer.items)
        assertTrue(p.ended.isEmpty())
        p.answer = { RemoteResult.Ok(PostLook(look = it, state = PostState.FOUND, items = 3, photos = 2, videos = 1, started = true)) }
        advanceTimeBy(1_001)
        val whole = p.looks.followed.value.getValue("L9")
        assertTrue(whole.ended)
        assertEquals(3, whole.answer.items)
        assertEquals(listOf(whole), p.ended)
    }

    @Test
    fun an_event_ends_it_at_once_but_only_from_its_computer() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "L2", share)
        runCurrent()
        p.told.emit("other-pc" to PostLook(look = "L2", state = PostState.NOTHING, reason = PostReason.SIGN_IN))
        p.told.emit("pc" to PostLook(look = "L2", state = PostState.LOOKING))
        runCurrent()
        assertFalse("another computer's word, or still looking, ends nothing", p.looks.followed.value.getValue("L2").ended)
        p.told.emit("pc" to PostLook(look = "L2", state = PostState.NOTHING, reason = PostReason.SIGN_IN))
        runCurrent()
        val f = p.looks.followed.value.getValue("L2")
        assertEquals(PostState.NOTHING, f.answer.state)
        assertEquals(PostReason.SIGN_IN, f.answer.reason)
        assertEquals(0, p.asked)
        assertEquals(listOf(f), p.ended)
    }

    @Test
    fun the_share_sheet_showing_it_says_it_instead_of_a_notification() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "L3", share)
        runCurrent() // Its events heard from now on.
        p.looks.watch("L3")
        assertTrue(p.looks.isWatched("L3"))
        p.told.emit("pc" to PostLook(look = "L3", state = PostState.FAILED, reason = PostReason.REFUSED))
        runCurrent()
        assertTrue(p.looks.followed.value.getValue("L3").ended)
        assertTrue("seen on the sheet: no notification", p.ended.isEmpty())
        p.looks.unwatch("L3")
        assertFalse(p.looks.isWatched("L3"))
        // Shown twice (the sheet, then again after it came back): watched until both let go.
        p.looks.follow("pc", "Office PC", "L4", share)
        p.looks.watch("L4")
        p.looks.watch("L4")
        p.looks.unwatch("L4")
        p.told.emit("pc" to PostLook(look = "L4", state = PostState.FOUND, items = 1, photos = 1))
        runCurrent()
        assertTrue(p.ended.isEmpty())
    }

    @Test
    fun a_computer_that_no_longer_knows_it_says_it_stopped() = runTest {
        val p = Phone(this, pace) { RemoteResult.Err(Failure.NOT_SUPPORTED, PostLooks.NO_SUCH_LOOK, status = 404) }
        p.looks.follow("pc", "Office PC", "L5", share)
        advanceTimeBy(1_001)
        val f = p.looks.followed.value.getValue("L5")
        assertEquals(PostState.FAILED, f.answer.state)
        assertEquals(PostReason.STOPPED, f.answer.reason)
        assertEquals(listOf(f), p.ended)
    }

    @Test
    fun an_older_computer_or_no_answer_in_time_lets_it_go_quietly() = runTest {
        // An older DDM there now (404 with no code): nothing more to hear, nothing made up.
        val old = Phone(this, pace) { RemoteResult.Err(Failure.NOT_SUPPORTED, status = 404) }
        old.looks.follow("pc", "Office PC", "L6", share)
        advanceTimeBy(1_001)
        assertNull(old.looks.followed.value["L6"])
        assertEquals(listOf("L6"), old.dropped.map { it.look })
        assertTrue(old.ended.isEmpty())

        // Out of reach: asked again (often, then less), let go after giveUpMs.
        val away = Phone(this, pace) { RemoteResult.Err(Failure.UNREACHABLE) }
        away.looks.follow("pc", "Office PC", "L7", share)
        advanceTimeBy(60_000)
        assertEquals("every second for the first minute", 59, away.asked)
        advanceTimeBy(60_000)
        assertEquals("then every five", 59 + 12, away.asked)
        assertFalse(away.looks.followed.value.getValue("L7").ended)
        advanceTimeBy(600_000)
        assertNull(away.looks.followed.value["L7"])
        assertEquals(listOf("L7"), away.dropped.map { it.look })
        assertTrue(away.ended.isEmpty())
    }

    @Test
    fun the_last_twenty_that_ended_are_kept() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "looking", share)
        repeat(25) { i ->
            p.looks.follow("pc", "Office PC", "e$i", share)
            p.looks.heard("pc", PostLook(look = "e$i", state = PostState.NOTHING, reason = PostReason.EMPTY))
        }
        val m = p.looks.followed.value
        assertEquals(PostLooks.KEEP_ENDED, m.values.count { it.ended })
        assertTrue("the oldest went first", "e0" !in m && "e24" in m)
        assertTrue("the one looking stays", "looking" in m)
    }

    @Test
    fun an_events_data_is_read_as_the_computer_writes_it() {
        val a = postAnswer("""{"look":"ab12","state":"nothing","reason":"sign-in","title":"Ann - A trip","later":1}""")!!
        assertEquals(PostState.NOTHING, a.state)
        assertEquals(PostReason.SIGN_IN, a.reason)
        assertEquals("Ann - A trip", a.title)
        val found = postAnswer("""{"look":"cd34","state":"found","items":4,"photos":3,"videos":1,"started":false}""")!!
        assertEquals(4, found.items)
        assertFalse(found.started)
        assertNull("not one: no look", postAnswer("""{"state":"found"}"""))
        assertNull("not one: not JSON", postAnswer("ping"))
    }

    @Test
    fun nothing_to_follow_without_a_look() = runTest {
        val p = Phone(this, pace, ::looking)
        p.looks.follow("pc", "Office PC", "", share)
        assertTrue(p.looks.followed.value.isEmpty())
    }

    @Test
    fun a_torrent_the_computer_reads_is_followed_too() = runTest {
        val p = Phone(this, pace, ::looking)
        val magnet = ShareBody(url = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10")
        p.looks.follow("pc", "Office PC", AddAnswer(pending = true, torrent = "T1"), magnet)
        p.looks.follow("pc", "Office PC", AddAnswer(post = true, look = "L1"), share)
        // An older DDM reads it without a word more, and a plain file has nothing to follow.
        p.looks.follow("pc", "Office PC", AddAnswer(pending = true), magnet)
        p.looks.follow("pc", "Office PC", AddAnswer(id = 7), share)
        runCurrent()
        assertEquals(mapOf("T1" to true, "L1" to false), p.looks.followed.value.mapValues { it.value.torrent })
        p.told.emit("pc" to PostLook(look = "T1", state = PostState.NOTHING, reason = PostReason.EXISTS))
        runCurrent()
        assertEquals(listOf("T1" to PostReason.EXISTS), p.ended.map { it.look to it.answer.reason })
    }
}
