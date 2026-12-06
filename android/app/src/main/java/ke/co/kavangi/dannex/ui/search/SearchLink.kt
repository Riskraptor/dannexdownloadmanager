package ke.co.kavangi.dannex.ui.search

import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.remote.HitDetail
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.SearchPage
import ke.co.kavangi.dannex.remote.SearchQuery
import ke.co.kavangi.dannex.remote.SearchStarted
import ke.co.kavangi.dannex.remote.search
import ke.co.kavangi.dannex.remote.searchAskOn
import ke.co.kavangi.dannex.remote.searchDetail
import ke.co.kavangi.dannex.remote.searchNow

/**
 * What the Search tab asks the paired computers through: the app's client and its computers
 * here, a stand-in in the tests (`SearchViewModelTest`). Each call answers null when computer
 * [id] isn't paired (any more).
 */
interface SearchLink {
    /** The computer searched: [chosen] while it is paired, else the first that answers, else the first. */
    fun computer(chosen: String?): String?

    fun name(id: String?): String?

    suspend fun search(id: String, q: SearchQuery): RemoteResult<SearchPage>?

    suspend fun detail(id: String, hash: String): RemoteResult<HitDetail>?

    suspend fun now(id: String, q: String): RemoteResult<SearchStarted>?

    suspend fun askOn(id: String): RemoteResult<String>?

    /** The computer didn't answer: its way there looked at again now (home, or from anywhere). */
    fun recheck(id: String)
}

class GraphSearchLink(private val g: Graph) : SearchLink {
    override fun computer(chosen: String?): String? =
        chosen?.takeIf { id -> g.computers.list.value.any { it.caSha256 == id } }
            ?: g.computers.states.value.values.firstOrNull { it.link == Link.CONNECTED }?.id
            ?: g.computers.list.value.firstOrNull()?.caSha256

    override fun name(id: String?): String? = g.computers.list.value.firstOrNull { it.caSha256 == id }?.name

    override suspend fun search(id: String, q: SearchQuery) = g.computers.target(id)?.let { g.client.search(it, q) }

    override suspend fun detail(id: String, hash: String) = g.computers.target(id)?.let { g.client.searchDetail(it, hash) }

    override suspend fun now(id: String, q: String) = g.computers.target(id)?.let { g.client.searchNow(it, q) }

    override suspend fun askOn(id: String) = g.computers.target(id)?.let { g.client.searchAskOn(it) }

    override fun recheck(id: String) {
        g.computers.refresh(id)
    }
}
