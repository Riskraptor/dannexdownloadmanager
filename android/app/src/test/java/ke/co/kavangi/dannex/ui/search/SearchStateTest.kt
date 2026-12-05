package ke.co.kavangi.dannex.ui.search

import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Every outcome of a search shows something (the owner saw "a pop then nothing"): each answer,
 * each failure and each lookup maps to a state the Search tab draws.
 */
class SearchStateTest {
    private val typed = SearchUi(query = "ubuntu", searchedOnce = true)
    private val hit = Hit("08ada5a7a6183aae1e09d831df6748d566095a10", "Sintel", 1, 4, 1, 0, null, "video", "magnet:?", 1)

    @Test
    fun each_failure_has_a_state_of_its_own() {
        for (f in Failure.entries) {
            val s = shown(typed.copy(failure = f), hasComputers = true)
            when (f) {
                Failure.SEARCH_OFF -> assertEquals(Shown.Off(AskOn.NOT_ASKED), s)
                Failure.NOT_SUPPORTED -> assertEquals(Shown.Old, s)
                in AWAY -> assertEquals(Shown.Away(f), s)
                else -> assertEquals(Shown.Failed(f), s)
            }
        }
    }

    @Test
    fun an_answer_with_nothing_says_why_never_a_blank() {
        // The index empty: what the computer's look for torrents does.
        assertEquals(Shown.Empty("starting"), shown(typed.copy(indexed = 0, state = "starting"), true))
        // Nothing matched: how big the index is and how fast it grows.
        assertEquals(
            Shown.Nothing(48_210, 640, "crawling", null),
            shown(typed.copy(indexed = 48_210, perHour = 640, state = "crawling"), true),
        )
        // While the first page comes, and once it came with results.
        assertEquals(Shown.Loading, shown(typed.copy(loading = true, searchedOnce = false), true))
        assertEquals(Shown.Results, shown(typed.copy(hits = listOf(hit), loading = true), true))
        // A magnet link's lookup, then its failure.
        assertEquals(Shown.LookingUp, shown(typed.copy(lookup = Lookup.LOOKING), true))
        assertEquals(Shown.LookupFailed, shown(typed.copy(lookup = Lookup.NOT_FOUND), true))
        // One letter or nothing typed: the hint, not "nothing found".
        assertEquals(Shown.Hint, shown(SearchUi(query = "u", searchedOnce = true, indexed = 5), true))
        assertEquals(Shown.Hint, shown(SearchUi(), true))
        // No computer: pair one, whatever else.
        assertEquals(Shown.NoComputer, shown(typed.copy(failure = Failure.BUSY), false))
    }

    @Test
    fun asking_the_computer_to_turn_search_on_is_followed_through() {
        val off = typed.copy(failure = Failure.SEARCH_OFF)
        for (a in AskOn.entries) {
            assertEquals(Shown.Off(a), shown(off.copy(askOn = a), true))
        }
        // Once it is on, the results show: no state left over from the question.
        val on = off.copy(failure = null, askOn = AskOn.NOT_ASKED, indexed = 3, hits = listOf(hit))
        assertEquals(Shown.Results, shown(on, true))
        assertNotEquals(Shown.Hint, shown(off, true))
        assertTrue(Failure.BUSY in AWAY && Failure.UNREACHABLE in AWAY)
    }

    @Test
    fun a_computer_asked_again_stays_away_while_it_is_asked() {
        // Asked again on its own: the same "away" page with its comet, never the skeleton then the
        // failure in turn.
        val again = typed.copy(failure = Failure.BUSY, loading = true, retrying = true)
        assertEquals(Shown.Away(Failure.BUSY, retrying = true), shown(again, true))
        // Given up: still away, the question over.
        assertEquals(Shown.Away(Failure.BUSY, retrying = false), shown(again.copy(loading = false, retrying = false), true))
    }
}
