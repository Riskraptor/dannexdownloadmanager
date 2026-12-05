package ke.co.kavangi.dannex.ui.search

import androidx.lifecycle.SavedStateHandle
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.remote.HitDetail
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Search
import ke.co.kavangi.dannex.remote.SearchPage
import ke.co.kavangi.dannex.remote.SearchQuery
import ke.co.kavangi.dannex.remote.SearchStarted
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The Search tab's searches as the person types, against a stand-in computer whose answers take
 * the time each test gives them (virtual time): the newest words always win, a search under way
 * is cancelled by a newer one, a computer that doesn't answer is asked again for a bounded time
 * and then said so, never a spinner for good.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class SearchViewModelTest {
    private val dispatcher = StandardTestDispatcher()

    @Before
    fun up() = Dispatchers.setMain(dispatcher)

    @After
    fun down() = Dispatchers.resetMain()

    private fun hit(name: String, i: Int = 0) =
        Hit("%040x".format(name.hashCode().toLong() * 1000 + i).takeLast(40), name, 1, 4, 1, 0, null, "video", "magnet:?", 1)

    /** A paired computer, "pc", whose search answers as [answer] says (300 ms, the words' one result, by default). */
    private class Computer : SearchLink {
        val asked = mutableListOf<SearchQuery>()
        val cancelled = mutableListOf<String>()
        val details = mutableListOf<String>()
        var rechecked = 0
        var answer: suspend (SearchQuery) -> RemoteResult<SearchPage> = { q ->
            delay(300)
            RemoteResult.Ok(SearchPage(listOf(Hit("%040x".format(q.q.length), q.q, 1, 4, 1, 0, null, "video", "magnet:?", 1)), q.page, 1, 1, 100, true))
        }
        var detail: suspend (String) -> RemoteResult<HitDetail> = { RemoteResult.Err(Failure.NOT_SUPPORTED, "looking", status = 404) }

        override fun computer(chosen: String?) = "pc"
        override fun name(id: String?) = "Desk"
        override suspend fun search(id: String, q: SearchQuery): RemoteResult<SearchPage> {
            asked += q
            try {
                return answer(q)
            } catch (e: CancellationException) {
                cancelled += q.q
                throw e
            }
        }

        override suspend fun detail(id: String, hash: String): RemoteResult<HitDetail> {
            details += hash
            delay(100)
            return detail(hash)
        }

        override suspend fun now(id: String, q: String): RemoteResult<SearchStarted> = RemoteResult.Ok(SearchStarted(true, null, null))
        override suspend fun askOn(id: String): RemoteResult<String> = RemoteResult.Ok("asked")
        override fun recheck(id: String) {
            rechecked++
        }
    }

    private fun TestScope.vm(c: Computer) = SearchViewModel(c, SavedStateHandle()) { testScheduler.currentTime }

    private fun TestScope.type(vm: SearchViewModel, words: String, apart: Long) {
        for (n in 1..words.length) {
            vm.setQuery(words.take(n))
            advanceTimeBy(apart)
        }
    }

    @Test
    fun typing_fast_asks_once_for_the_last_words() = runTest(dispatcher) {
        val c = Computer()
        val vm = vm(c)
        type(vm, "ubuntu", 100)
        advanceUntilIdle()
        assertEquals(listOf("ubuntu"), c.asked.map { it.q })
        assertEquals("ubuntu", vm.ui.value.hits.single().name)
        assertFalse(vm.ui.value.loading)
    }

    @Test
    fun a_newer_search_cancels_the_one_under_way_and_only_its_answer_shows() = runTest(dispatcher) {
        val c = Computer()
        // Each answer takes longer than the pause between the letters.
        c.answer = { q ->
            delay(900)
            RemoteResult.Ok(SearchPage(listOf(hit(q.q)), 1, 1, 1, 100, true))
        }
        val vm = vm(c)
        type(vm, "debian", 400)
        advanceUntilIdle()
        // Every search but the last was dropped while under way, never shown.
        val asked = c.asked.map { it.q }
        assertEquals("debian", asked.last())
        assertEquals(asked.dropLast(1), c.cancelled)
        assertEquals("debian", vm.ui.value.hits.single().name)
        // Each newer search carries a higher number, for the computer to put it first.
        val numbers = c.asked.map { it.n!! }
        assertEquals(numbers.sorted(), numbers)
        assertEquals(numbers.size, numbers.toSet().size)
    }

    @Test
    fun a_computer_that_never_answers_is_said_so_within_bounds() = runTest(dispatcher) {
        val c = Computer()
        // Each request runs out at the client's deadline.
        c.answer = {
            delay(Search.DEADLINE_MS)
            RemoteResult.Err(Failure.UNREACHABLE)
        }
        val vm = vm(c)
        vm.setQuery("ubuntu")
        advanceTimeBy(SearchViewModel.TYPING_MS + Search.DEADLINE_MS + 10)
        // Asking again by itself, saying so meanwhile.
        assertEquals(Shown.Away(Failure.UNREACHABLE, retrying = true), shown(vm.ui.value, true))
        advanceUntilIdle()
        val u = vm.ui.value
        assertEquals(Shown.Away(Failure.UNREACHABLE, retrying = false), shown(u, true))
        assertFalse(u.loading)
        // Asked again with the way there looked at again, within the time allowed.
        assertTrue(c.asked.size in 2..3)
        assertEquals(c.asked.size - 1, c.rechecked)
        assertTrue(testScheduler.currentTime <= SearchViewModel.TYPING_MS + SearchViewModel.RETRY_FOR_MS + Search.DEADLINE_MS)
        // Try again asks at once.
        c.answer = { RemoteResult.Ok(SearchPage(listOf(hit("ubuntu")), 1, 1, 1, 100, true)) }
        vm.search()
        advanceUntilIdle()
        assertEquals(Shown.Results, shown(vm.ui.value, true))
    }

    @Test
    fun a_busy_computer_is_asked_again_and_its_answer_shows() = runTest(dispatcher) {
        val c = Computer()
        var n = 0
        c.answer = { q ->
            delay(200)
            if (n++ == 0) {
                RemoteResult.Err(Failure.BUSY, "no-answer", status = 503)
            } else {
                RemoteResult.Ok(SearchPage(listOf(hit(q.q)), 1, 1, 1, 100, true))
            }
        }
        val vm = vm(c)
        vm.setQuery("arch linux")
        advanceTimeBy(SearchViewModel.TYPING_MS + 300)
        assertEquals(Shown.Away(Failure.BUSY, retrying = true), shown(vm.ui.value, true))
        advanceUntilIdle()
        assertEquals(Shown.Results, shown(vm.ui.value, true))
        assertEquals(0, c.rechecked)
    }

    @Test
    fun superseded_is_never_shown() = runTest(dispatcher) {
        val c = Computer()
        var n = 0
        c.answer = { q ->
            delay(100)
            if (n++ == 0) {
                RemoteResult.Err(Failure.BUSY, Search.SUPERSEDED, status = 503)
            } else {
                RemoteResult.Ok(SearchPage(listOf(hit(q.q)), 1, 1, 1, 100, true))
            }
        }
        val vm = vm(c)
        vm.setQuery("fedora")
        advanceUntilIdle()
        assertEquals(Shown.Results, shown(vm.ui.value, true))
        assertEquals(2, c.asked.size)
    }

    @Test
    fun a_lookup_stops_as_soon_as_other_words_are_typed() = runTest(dispatcher) {
        val c = Computer()
        val hash = "08ada5a7a6183aae1e09d831df6748d566095a10"
        c.answer = { q ->
            delay(100)
            val hits = if (q.q == hash) emptyList() else listOf(hit(q.q))
            RemoteResult.Ok(SearchPage(hits, 1, 1, hits.size.toLong(), 100, true))
        }
        val vm = vm(c)
        vm.setQuery(hash)
        advanceTimeBy(SearchViewModel.TYPING_MS + 3_000)
        assertEquals(Shown.LookingUp, shown(vm.ui.value, true))
        val asked = c.details.size
        assertTrue(asked >= 1)
        vm.setQuery("sintel")
        advanceUntilIdle()
        // No more lookups, and the new words' results, not the torrent looked up.
        assertEquals(asked, c.details.size)
        assertEquals("sintel", vm.ui.value.hits.single().name)
        assertEquals(Lookup.NONE, vm.ui.value.lookup)
    }

    @Test
    fun the_next_page_never_runs_over_newer_words() = runTest(dispatcher) {
        val c = Computer()
        c.answer = { q ->
            delay(100)
            RemoteResult.Ok(SearchPage((1..50).map { hit(q.q, it + q.page * 100) }, q.page, 3, 150, 100, true))
        }
        val vm = vm(c)
        vm.setQuery("mint")
        advanceUntilIdle()
        assertEquals(1, vm.ui.value.page)
        // New words typed, and the list scrolled to its end before they are searched.
        vm.setQuery("mint xfce")
        vm.more()
        runCurrent()
        advanceUntilIdle()
        assertEquals(listOf("mint" to 1, "mint xfce" to 1), c.asked.map { it.q to it.page })
        assertTrue(vm.ui.value.hits.all { it.name == "mint xfce" })
        // Then the next page of the new words.
        vm.more()
        advanceUntilIdle()
        assertEquals("mint xfce" to 2, c.asked.last().let { it.q to it.page })
        assertEquals(100, vm.ui.value.hits.size)
    }
}
