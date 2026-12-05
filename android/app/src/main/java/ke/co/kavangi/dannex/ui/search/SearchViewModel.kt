package ke.co.kavangi.dannex.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Search
import ke.co.kavangi.dannex.remote.SearchQuery
import ke.co.kavangi.dannex.remote.search
import ke.co.kavangi.dannex.remote.searchAskOn
import ke.co.kavangi.dannex.remote.searchDetail
import ke.co.kavangi.dannex.remote.searchNow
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
 * a kind, sizes, an order, more pages as the list is scrolled; asked again a little after the
 * person stops typing. A magnet link or a hash is looked up at once. Every answer ends in a
 * state the screen shows ([shown]): a computer away is asked again a few times by itself, a
 * search that is off can be asked to be turned on.
 */
class SearchViewModel(private val g: Graph, private val saved: SavedStateHandle) : ViewModel() {
    private val _ui = MutableStateFlow(SearchUi(query = saved["q"] ?: ""))
    val ui: StateFlow<SearchUi> = _ui.asStateFlow()
    private var job: Job? = null

    /** Each search asked: only the newest one's answer is shown. */
    private var seq = 0

    /** The computer searched: the chosen one, else the first that answers. */
    fun computer(): String? = _ui.value.computer?.takeIf { id -> g.computers.list.value.any { it.caSha256 == id } }
        ?: g.computers.states.value.values.firstOrNull { it.link == Link.CONNECTED }?.id
        ?: g.computers.list.value.firstOrNull()?.caSha256

    private fun nameOf(id: String?): String? = g.computers.list.value.firstOrNull { it.caSha256 == id }?.name

    fun setQuery(q: String) {
        saved["q"] = q
        _ui.value = _ui.value.copy(query = q, lookup = Lookup.NONE, lookingMore = null)
        job?.cancel()
        if (q.trim().length < 2) {
            seq++
            _ui.value = _ui.value.copy(hits = emptyList(), failure = null, retrying = false, loading = false, page = 0, searchedOnce = false)
            return
        }
        job = viewModelScope.launch {
            delay(350)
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
        _ui.value = _ui.value.copy(computer = id, computerName = nameOf(id), askOn = AskOn.NOT_ASKED)
        if (_ui.value.query.trim().length >= 2) search()
    }

    /** The keyboard's Search, Try again: one letter or none searches nothing (the hint stays). */
    fun search() {
        if (_ui.value.query.trim().length < 2) return
        job?.cancel()
        job = viewModelScope.launch { run(1) }
    }

    fun more() {
        val u = _ui.value
        if (u.loading || u.page >= u.pages || u.page == 0) return
        job = viewModelScope.launch { run(u.page + 1) }
    }

    /** Words: DDM looks at more of the DHT for a while (new matches show in later searches). */
    fun lookMore() {
        val id = computer() ?: return
        val t = g.computers.target(id) ?: return
        viewModelScope.launch {
            when (val r = g.client.searchNow(t, _ui.value.query.trim())) {
                is RemoteResult.Ok ->
                    if (r.value.lookup && r.value.hash != null) {
                        lookUp(id, r.value.hash)
                    } else {
                        _ui.value = _ui.value.copy(lookingMore = r.value.minutes ?: 10)
                    }
                is RemoteResult.Err -> _ui.value = _ui.value.copy(failure = r.failure)
            }
        }
    }

    /**
     * Asks the computer to turn its torrent search on: it asks the person there. Then the search
     * is tried again every few seconds for two minutes, until the person said yes.
     */
    fun askOn() {
        val id = computer() ?: return
        val t = g.computers.target(id) ?: return
        _ui.value = _ui.value.copy(askOn = AskOn.ASKING)
        viewModelScope.launch {
            when (val r = g.client.searchAskOn(t)) {
                is RemoteResult.Ok -> {
                    _ui.value = _ui.value.copy(askOn = if (r.value == "already-on") AskOn.ALREADY_ON else AskOn.ASKED)
                    val until = System.currentTimeMillis() + 120_000
                    // The Off state follows a search: its words are asked again until it is on.
                    while (System.currentTimeMillis() < until && _ui.value.failure == Failure.SEARCH_OFF) {
                        delay(4_000)
                        if (_ui.value.query.trim().length >= 2) run(1, quiet = true) else break
                    }
                }
                is RemoteResult.Err -> _ui.value = _ui.value.copy(askOn = AskOn.FAILED)
            }
        }
    }

    /**
     * [quiet]: asked again in the background (the state shown stays until the answer). [again]:
     * asked again by itself after the computer didn't answer (its "doesn't answer" stays, waiting).
     */
    private suspend fun run(page: Int, retries: Int = 2, quiet: Boolean = false, again: Boolean = false) {
        val mine = ++seq
        val u = _ui.value
        val id = computer()
        val t = id?.let { g.computers.target(it) }
        if (t == null) {
            _ui.value = u.copy(failure = Failure.NOT_PAIRED, loading = false, retrying = false, searchedOnce = true)
            return
        }
        _ui.value = when {
            quiet -> u.copy(computer = id, computerName = nameOf(id))
            again -> u.copy(loading = true, loadingPage = page, retrying = true, computer = id, computerName = nameOf(id))
            else -> u.copy(loading = true, loadingPage = page, failure = null, retrying = false, computer = id, computerName = nameOf(id))
        }
        val q = SearchQuery(
            q = u.query.trim(), type = u.type, sort = (if (u.reversed) "-" else "") + u.sort, page = page,
            min = u.minMb?.let { it shl 20 }, max = u.maxMb?.let { it shl 20 },
        )
        try {
            val r = g.client.search(t, q)
            if (mine != seq) return
            when (r) {
                is RemoteResult.Ok -> {
                    _ui.value = _ui.value.copy(
                        hits = if (page == 1) r.value.hits else _ui.value.hits + r.value.hits.filter { h -> _ui.value.hits.none { it.hash == h.hash } },
                        page = r.value.page, pages = r.value.pages, total = r.value.total, loading = false, searchedOnce = true,
                        indexed = r.value.indexed, crawling = r.value.crawling, state = r.value.state, perHour = r.value.perHour,
                        failure = null, retrying = false, askOn = AskOn.NOT_ASKED,
                    )
                    // A magnet link or a hash the index doesn't know yet: asked of the DHT now.
                    val hash = Search.hashOf(q.q)
                    if (page == 1 && hash != null && r.value.hits.isEmpty()) lookUp(id, hash)
                }
                is RemoteResult.Err -> {
                    // The computer busy or out of reach a moment: asked again by itself.
                    if (!quiet && retries > 0 && (r.failure == Failure.BUSY || r.failure == Failure.UNREACHABLE)) {
                        _ui.value = _ui.value.copy(failure = r.failure, loading = false, retrying = true, searchedOnce = true)
                        delay(3_000)
                        if (mine == seq) run(page, retries - 1, again = true)
                        return
                    }
                    _ui.value = _ui.value.copy(loading = false, failure = r.failure, retrying = false, searchedOnce = true)
                }
            }
        } finally {
            // Cancelled meanwhile (a newer search, the screen gone): never left loading.
            if (mine == seq && _ui.value.loading) _ui.value = _ui.value.copy(loading = false)
        }
    }

    /** `POST /api/search/now` with the magnet or hash, then `GET /api/search/{hash}` until it is found (a minute at most). */
    private suspend fun lookUp(id: String, hash: String) {
        val t = g.computers.target(id) ?: return
        _ui.value = _ui.value.copy(lookup = Lookup.LOOKING)
        g.client.searchNow(t, _ui.value.query.trim())
        val until = System.currentTimeMillis() + 60_000
        while (System.currentTimeMillis() < until) {
            when (val r = g.client.searchDetail(g.computers.target(id) ?: return, hash)) {
                is RemoteResult.Ok -> {
                    _ui.value = _ui.value.copy(hits = listOf(r.value.hit), total = 1, page = 1, pages = 1, lookup = Lookup.NONE)
                    return
                }
                is RemoteResult.Err -> if (r.code == "not-found") break
            }
            delay(2_000)
        }
        _ui.value = _ui.value.copy(lookup = Lookup.NOT_FOUND)
    }
}
