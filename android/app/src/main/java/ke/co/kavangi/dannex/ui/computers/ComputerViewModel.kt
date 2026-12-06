package ke.co.kavangi.dannex.ui.computers

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Computers
import ke.co.kavangi.dannex.remote.DownloadInfo
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteResult
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

enum class ListFilter { ALL, UNFINISHED, FINISHED }

/** One paired computer's screen: its list, its queues, what can be done to them. */
class ComputerViewModel(private val g: Graph, val id: String) : ViewModel() {
    val filter = MutableStateFlow(ListFilter.ALL)

    val state: StateFlow<ComputerState?> = combine(g.computers.states, filter) { m, _ -> m[id] }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), g.computers.state(id))

    private val _problems = MutableSharedFlow<Failure>(extraBufferCapacity = 4)

    /** What an action couldn't do, shown once. */
    val problems: SharedFlow<Failure> = _problems

    init {
        g.computers.setPace(Computers.Pace.WATCHED)
        g.computers.refresh(id)
    }

    override fun onCleared() {
        g.computers.setPace(Computers.Pace.FOREGROUND)
    }

    fun shown(all: List<DownloadInfo>, f: ListFilter) = when (f) {
        ListFilter.ALL -> all
        ListFilter.UNFINISHED -> all.filterNot { it.isDone }
        ListFilter.FINISHED -> all.filter { it.isDone }
    }

    private fun report(r: RemoteResult<*>) {
        if (r is RemoteResult.Err) _problems.tryEmit(r.failure)
    }

    fun toggle(d: DownloadInfo) = viewModelScope.launch {
        report(g.computers.act(id, if (d.isRunning) "pause" else "start", listOf(d.id)))
    }

    /** Remove from the computer's list; [deleteFile]: its file too (asked first). */
    fun remove(d: DownloadInfo, deleteFile: Boolean) = viewModelScope.launch {
        if (d.isRunning) g.computers.act(id, "pause", listOf(d.id))
        report(g.computers.act(id, if (deleteFile) "delete" else "remove", listOf(d.id)))
    }

    fun queue(name: String, start: Boolean) = viewModelScope.launch { report(g.computers.queue(id, name, start)) }

    /**
     * The computer's finished download [d] saved on this phone (`GET /api/file/{id}`, resumed
     * with ranges like any download): the same file asked twice is the same download.
     */
    fun saveToPhone(d: DownloadInfo, done: (Added) -> Unit) = viewModelScope.launch {
        val c = g.computers.list.value.firstOrNull { it.caSha256 == id } ?: return@launch
        done(g.downloads.saveFromComputer(c, d.id, d.file, d.size))
    }

    fun rename(name: String) = viewModelScope.launch { g.computers.rename(id, name) }

    fun unpair(done: () -> Unit) = viewModelScope.launch {
        g.computers.unpair(id)
        done()
    }

    fun retry() = g.computers.refresh(id)
}
