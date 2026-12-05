package ke.co.kavangi.dannex.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Search
import ke.co.kavangi.dannex.remote.SearchQuery
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** A magnet link or hash being looked up on the DHT by the computer. */
enum class Lookup { NONE, LOOKING, NOT_FOUND }

data class SearchUi(
    val query: String = "",
    val type: String = "",
    /** One of [Search.SORTS]. */
    val sort: String = "relevance",
    val reversed: Boolean = false,
    val minMb: Long? = null,
    val maxMb: Long? = null,
    /** The computer searched (its id), and its name, shown with every state. */
    val computer: String? = null,
    val computerName: String? = null,
    val hits: List<Hit> = emptyList(),
    val page: Int = 0,
    val pages: Int = 0,
    val total: Long = 0,
    /** How many torrents the computer's index holds, and whether it is collecting more now. */
    val indexed: Long? = null,
    val crawling: Boolean = false,
    /** What its look for torrents does (`Search.STATES`), and how many it finds an hour. */
    val state: String = "",
    val perHour: Int = 0,
    val loading: Boolean = false,
    /** The page being asked for while [loading] (1: new words, the list renewed; more: its next page). */
    val loadingPage: Int = 0,
    val failure: Failure? = null,
    /** The computer didn't answer (busy, out of reach a moment): DDM asks it again by itself. */
    val retrying: Boolean = false,
    val searchedOnce: Boolean = false,
    val lookup: Lookup = Lookup.NONE,
    /** "Look for more" started: DDM crawls harder for these minutes. */
    val lookingMore: Int? = null,
    /** Asking the computer to turn its search on. */
    val askOn: AskOn = AskOn.NOT_ASKED,
)

/**
 * Torrent search through a paired computer's DDM (what it collected from the public DHT): words,
 * a kind, sizes, an order, more pages as the list is scrolled; asked a moment after the person
 * stops typing ([TYPING_MS]). A magnet link or a hash is looked up at once. Every answer ends in
 * a state the screen shows ([shown]).
 *
 * The newest words always win: a newer search cancels the one under way (its request dropped,
 * not left to run out while the next waits), and an answer to anything older is never shown. A
 * computer that doesn't answer is asked again by itself, its way there looked at again first,
 * for [RETRY_FOR_MS] at most, each request answered within [Search.DEADLINE_MS]: the phone never
 * waits on it for good, it says the computer doesn't answer and offers Try again.
 */
class SearchViewModel(
    private val link: SearchLink,
    private val saved: SavedStateHandle,
    /** Milliseconds, for how long the computer is asked again (the tests' virtual time). */
    private val clock: () -> Long = { System.nanoTime() / 1_000_000 },
) : ViewModel() {
    private val _ui = MutableStateFlow(SearchUi(query = saved["q"] ?: ""))
    val ui: StateFlow<SearchUi> = _ui.asStateFlow()

    /** The first page's search (or the wait while typing), the next page's, a lookup, asking to turn it on. */
    private var job: Job? = null
    private var moreJob: Job? = null
    private var lookJob: Job? = null
    private var askJob: Job? = null

    /** Each search asked: only the newest one's answer is shown. */
    private var seq = 0

    /** The searches' numbers for the computer ([SearchQuery.n]): rising, an app started again too. */
    private val numbered = System.currentTimeMillis()

    /** The computer searched: the chosen one, else the first that answers. */
    fun computer(): String? = link.computer(_ui.value.computer)

    /** Everything under way for older words or another computer, stopped. */
    private fun stopAll() {
        seq++
        job?.cancel()
        moreJob?.cancel()
        lookJob?.cancel()
    }

    fun setQuery(q: String) {
        saved["q"] = q
        _ui.value = _ui.value.copy(query = q, lookup = Lookup.NONE, lookingMore = null)
        stopAll()
        if (q.trim().length < 2) {
            _ui.value = _ui.value.copy(hits = emptyList(), failure = null, retrying = false, loading = false, page = 0, searchedOnce = false)
            return
        }
        job = viewModelScope.launch {
            delay(TYPING_MS)
            run(1)
        }
    }

    fun setFilters(
        type: String = _ui.value.type,
        sort: String = _ui.value.sort,
        reversed: Boolean = _ui.value.reversed,
        minMb: Long? = _ui.value.minMb,
        maxMb: Long? = _ui.value.maxMb,
    ) {
        _ui.value = _ui.value.copy(type = type, sort = sort, reversed = reversed, minMb = minMb, maxMb = maxMb)
        if (_ui.value.query.trim().length >= 2) search()
    }

    fun setComputer(id: String) {
        askJob?.cancel()
        _ui.value = _ui.value.copy(computer = id, computerName = link.name(id), askOn = AskOn.NOT_ASKED)
        if (_ui.value.query.trim().length >= 2) search()
    }

    /** The keyboard's Search, Try again: one letter or none searches nothing (the hint stays). */
    fun search() {
        if (_ui.value.query.trim().length < 2) return
        stopAll()
        job = viewModelScope.launch { run(1) }
    }

    /** The next page, as the list is scrolled to its end: never over a newer search or one under way. */
    fun more() {
        val u = _ui.value
        if (u.loading || u.page >= u.pages || u.page == 0) return
        if (job?.isActive == true || moreJob?.isActive == true) return
        moreJob = viewModelScope.launch { run(u.page + 1) }
    }

    /** Words: DDM looks at more of the DHT for a while (new matches show in later searches). */
    fun lookMore() {
        val id = computer() ?: return
        val words = _ui.value.query.trim()
        lookJob?.cancel()
        lookJob = viewModelScope.launch {
            when (val r = link.now(id, words)) {
                is RemoteResult.Ok ->
                    if (r.value.lookup && r.value.hash != null) {
                        lookUp(id, r.value.hash, words)
                    } else if (_ui.value.query.trim() == words) {
                        _ui.value = _ui.value.copy(lookingMore = r.value.minutes ?: 10)
                    }
                is RemoteResult.Err -> if (_ui.value.query.trim() == words) _ui.value = _ui.value.copy(failure = r.failure)
                null -> _ui.value = _ui.value.copy(failure = Failure.NOT_PAIRED)
            }
        }
    }

    /**
     * Asks the computer to turn its torrent search on: it asks the person there. Then the search
     * is tried again every few seconds for two minutes, until the person said yes.
     */
    fun askOn() {
        val id = computer() ?: return
        _ui.value = _ui.value.copy(askOn = AskOn.ASKING)
        askJob?.cancel()
        askJob = viewModelScope.launch {
            when (val r = link.askOn(id)) {
                is RemoteResult.Ok -> {
                    _ui.value = _ui.value.copy(askOn = if (r.value == "already-on") AskOn.ALREADY_ON else AskOn.ASKED)
                    // The Off state follows a search: its words are asked again until it is on.
                    repeat((ASK_ON_FOR_MS / ASK_ON_EVERY_MS).toInt()) {
                        if (_ui.value.failure != Failure.SEARCH_OFF) return@launch
                        delay(ASK_ON_EVERY_MS)
                        if (_ui.value.query.trim().length < 2) return@launch
                        if (job?.isActive != true) run(1, quiet = true)
                    }
                }
                else -> _ui.value = _ui.value.copy(askOn = AskOn.FAILED)
            }
        }
    }

    /**
     * Page [page] of the words typed. [quiet]: asked again in the background (the state shown
     * stays until the answer, nothing asked again on a failure). The computer busy, out of reach,
     * or slower than [Search.DEADLINE_MS]: asked again after [RETRY_AFTER_MS] (more each time),
     * its way there looked at again, while [RETRY_FOR_MS] lasts; its "doesn't answer" shows
     * meanwhile, then stays with Try again.
     */
    private suspend fun run(page: Int, quiet: Boolean = false) {
        val mine = ++seq
        val since = clock()
        var tries = 0
        try {
            while (true) {
                val u = _ui.value
                val id = computer()
                if (id == null) {
                    _ui.value = u.copy(failure = Failure.NOT_PAIRED, loading = false, retrying = false, searchedOnce = true)
                    return
                }
                _ui.value = when {
                    quiet -> u.copy(computer = id, computerName = link.name(id))
                    tries > 0 -> u.copy(loading = true, loadingPage = page, retrying = true, computer = id, computerName = link.name(id))
                    else -> u.copy(loading = true, loadingPage = page, failure = null, retrying = false, computer = id, computerName = link.name(id))
                }
                val q = SearchQuery(
                    q = u.query.trim(), type = u.type, sort = (if (u.reversed) "-" else "") + u.sort, page = page,
                    min = u.minMb?.let { it shl 20 }, max = u.maxMb?.let { it shl 20 }, n = numbered + mine,
                )
                val r = link.search(id, q) ?: RemoteResult.Err(Failure.NOT_PAIRED)
                if (mine != seq) return
                when (r) {
                    is RemoteResult.Ok -> {
                        val now = _ui.value
                        _ui.value = now.copy(
                            hits = if (page == 1) r.value.hits else now.hits + r.value.hits.filter { h -> now.hits.none { it.hash == h.hash } },
                            page = r.value.page, pages = r.value.pages, total = r.value.total, loading = false, searchedOnce = true,
                            indexed = r.value.indexed, crawling = r.value.crawling, state = r.value.state, perHour = r.value.perHour,
                            failure = null, retrying = false, askOn = AskOn.NOT_ASKED,
                        )
                        // A magnet link or a hash the index doesn't know yet: asked of the DHT now.
                        val hash = Search.hashOf(q.q)
                        if (page == 1 && hash != null && r.value.hits.isEmpty()) lookUp(id, hash, q.q)
                        return
                    }
                    is RemoteResult.Err -> {
                        // A newer search of this phone reached the computer first (another
                        // screen's): this one is simply asked again.
                        val superseded = r.code == Search.SUPERSEDED
                        val failure = if (superseded) Failure.BUSY else r.failure
                        val wait = RETRY_AFTER_MS * (tries + 1)
                        if (!quiet && failure in AGAIN && clock() - since + wait < RETRY_FOR_MS) {
                            tries++
                            if (failure != Failure.BUSY) link.recheck(id)
                            _ui.value = _ui.value.copy(failure = failure, loading = false, retrying = true, searchedOnce = true)
                            delay(wait)
                            if (mine != seq) return
                            continue
                        }
                        if (!quiet || failure != Failure.BUSY) {
                            _ui.value = _ui.value.copy(loading = false, failure = failure, retrying = false, searchedOnce = true)
                        }
                        return
                    }
                }
            }
        } finally {
            // Cancelled meanwhile (a newer search, the screen gone): never left loading.
            if (mine == seq && _ui.value.loading) _ui.value = _ui.value.copy(loading = false, retrying = false)
        }
    }

    /**
     * `POST /api/search/now` with the magnet or hash, then `GET /api/search/{hash}` every
     * [LOOKUP_EVERY_MS] until it is found, for [LOOKUP_FOR_MS] at most; given up as soon as other
     * words are typed (their search cancels it).
     */
    private suspend fun lookUp(id: String, hash: String, words: String) {
        fun still() = _ui.value.query.trim() == words.trim()
        if (!still()) return
        _ui.value = _ui.value.copy(lookup = Lookup.LOOKING)
        link.now(id, words)
        repeat((LOOKUP_FOR_MS / LOOKUP_EVERY_MS).toInt()) {
            if (!still()) return
            when (val r = link.detail(id, hash)) {
                is RemoteResult.Ok -> {
                    if (still()) _ui.value = _ui.value.copy(hits = listOf(r.value.hit), total = 1, page = 1, pages = 1, lookup = Lookup.NONE)
                    return
                }
                is RemoteResult.Err -> if (r.code == "not-found") {
                    if (still()) _ui.value = _ui.value.copy(lookup = Lookup.NOT_FOUND)
                    return
                }
                null -> return
            }
            delay(LOOKUP_EVERY_MS)
        }
        if (still()) _ui.value = _ui.value.copy(lookup = Lookup.NOT_FOUND)
    }

    companion object {
        /** The typing rested this long: its words searched (a newer key cancels the wait). */
        const val TYPING_MS = 250L

        /** The computer asked again after this, twice as long the second time. */
        const val RETRY_AFTER_MS = 1_000L

        /** Asked again only while this lasts from the first try; then "doesn't answer", Try again. */
        const val RETRY_FOR_MS = 20_000L

        const val LOOKUP_EVERY_MS = 2_000L
        const val LOOKUP_FOR_MS = 60_000L
        const val ASK_ON_EVERY_MS = 4_000L
        const val ASK_ON_FOR_MS = 120_000L

        /** Failures asked again by themselves: the computer busy, or out of reach a moment. */
        val AGAIN = setOf(Failure.BUSY, Failure.UNREACHABLE, Failure.REFUSED)
    }
}
