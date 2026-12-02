package ke.co.kavangi.dannex.ui.search

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.SearchQuery
import ke.co.kavangi.dannex.remote.search
import ke.co.kavangi.dannex.remote.searchNow
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class SearchUi(
    val query: String = "",
    val type: String = "",
    val sort: String = "seeders",
    val minMb: Long? = null,
    val maxMb: Long? = null,
    val computer: String? = null,
    val hits: List<Hit> = emptyList(),
    val page: Int = 0,
    val pages: Int = 0,
    val total: Int = 0,
    val loading: Boolean = false,
    val failure: Failure? = null,
    val searchedOnce: Boolean = false,
)

/**
 * Torrent search through a paired computer's DDM (its index): words, a kind, sizes, an order,
 * more pages as the list is scrolled; asked again a little after the person stops typing.
 */
class SearchViewModel(private val g: Graph, private val saved: SavedStateHandle) : ViewModel() {
    private val _ui = MutableStateFlow(SearchUi(query = saved["q"] ?: ""))
    val ui: StateFlow<SearchUi> = _ui.asStateFlow()
    private var job: Job? = null

    /** The computer searched: the chosen one, else the first that answers. */
    fun computer(): String? = _ui.value.computer?.takeIf { id -> g.computers.list.value.any { it.caSha256 == id } }
        ?: g.computers.states.value.values.firstOrNull { it.link == Link.CONNECTED }?.id
        ?: g.computers.list.value.firstOrNull()?.caSha256

    fun setQuery(q: String) {
        saved["q"] = q
        _ui.value = _ui.value.copy(query = q)
        job?.cancel()
        if (q.trim().length < 2) {
            _ui.value = _ui.value.copy(hits = emptyList(), failure = null, loading = false, page = 0)
            return
        }
        job = viewModelScope.launch {
            delay(350)
            run(1)
        }
    }

    fun setFilters(type: String = _ui.value.type, sort: String = _ui.value.sort, minMb: Long? = _ui.value.minMb, maxMb: Long? = _ui.value.maxMb) {
        _ui.value = _ui.value.copy(type = type, sort = sort, minMb = minMb, maxMb = maxMb)
        if (_ui.value.query.trim().length >= 2) search()
    }

    fun setComputer(id: String) {
        _ui.value = _ui.value.copy(computer = id)
        if (_ui.value.query.trim().length >= 2) search()
    }

    fun search() {
        job?.cancel()
        job = viewModelScope.launch { run(1) }
    }

    fun more() {
        val u = _ui.value
        if (u.loading || u.page >= u.pages || u.page == 0) return
        job = viewModelScope.launch { run(u.page + 1) }
    }

    /** DDM searches its sources now; the results come in a moment. */
    fun searchNow() {
        val id = computer() ?: return
        val t = g.computers.target(id) ?: return
        viewModelScope.launch {
            g.client.searchNow(t, _ui.value.query.trim())
            delay(1_500)
            run(1)
        }
    }

    private suspend fun run(page: Int) {
        val u = _ui.value
        val id = computer()
        val t = id?.let { g.computers.target(it) }
        if (t == null) {
            _ui.value = u.copy(failure = Failure.NOT_PAIRED, loading = false)
            return
        }
        _ui.value = u.copy(loading = true, failure = null, computer = id)
        val q = SearchQuery(
            q = u.query.trim(), type = u.type, sort = u.sort, page = page,
            min = u.minMb?.let { it shl 20 }, max = u.maxMb?.let { it shl 20 },
        )
        when (val r = g.client.search(t, q)) {
            is RemoteResult.Ok -> _ui.value = _ui.value.copy(
                hits = if (page == 1) r.value.hits else _ui.value.hits + r.value.hits.filter { h -> _ui.value.hits.none { it.hash == h.hash } },
                page = r.value.page, pages = r.value.pages, total = r.value.total, loading = false, searchedOnce = true,
            )
            is RemoteResult.Err -> _ui.value = _ui.value.copy(loading = false, failure = r.failure, searchedOnce = true)
        }
    }
}
