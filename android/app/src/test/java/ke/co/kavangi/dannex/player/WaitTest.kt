package ke.co.kavangi.dannex.player

import org.junit.Assert.assertEquals
import org.junit.Test

/** What the player says while it waits: the comet stops when there is nothing to wait for. */
class WaitTest {
    private fun wait(playing: String? = "a", ready: String? = "a", buffering: Boolean = false, problem: PlayProblem = PlayProblem.NONE, retries: Int = 0) =
        waitOf(playing, ready, buffering, problem != PlayProblem.NONE, problem, retries)

    @Test
    fun a_file_starts_until_it_can_be_played() {
        assertEquals(Wait.STARTING, wait(ready = null))
        assertEquals(Wait.NONE, wait())
        assertEquals(Wait.MORE, wait(buffering = true))
        assertEquals(Wait.NONE, wait(playing = null, ready = null))
    }

    @Test
    fun the_next_episode_starts_and_is_ready_in_its_turn() {
        assertEquals("the one before was ready, this one isn't", Wait.STARTING, wait(playing = "b", ready = "a", buffering = true))
        assertEquals("it plays: nothing goes round over it", Wait.NONE, wait(playing = "b", ready = "b"))
    }

    @Test
    fun a_dropped_line_reads_the_same_through_every_try() {
        assertEquals(Wait.AGAIN, wait(problem = PlayProblem.NETWORK))
        assertEquals("asked again", Wait.AGAIN, wait(buffering = true, retries = 1))
        assertEquals(Wait.AGAIN, wait(problem = PlayProblem.NETWORK, retries = 1))
        assertEquals("back", Wait.NONE, wait(retries = 1))
        assertEquals("given up: the error is said instead", Wait.NONE, wait(problem = PlayProblem.NETWORK, retries = AGAIN_TRIES))
        assertEquals("a file it can't play", Wait.NONE, wait(problem = PlayProblem.FORMAT))
    }
}
