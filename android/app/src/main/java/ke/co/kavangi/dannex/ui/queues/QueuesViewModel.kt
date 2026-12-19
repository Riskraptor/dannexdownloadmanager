package ke.co.kavangi.dannex.ui.queues

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.downloads.reorder
import ke.co.kavangi.dannex.downloads.setQueue
import ke.co.kavangi.dannex.queues.QueueRules
import ke.co.kavangi.dannex.queues.Standing
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.util.Calendar

/** A queue as the screens show it: where it stands and what is left in it, in its order. */
data class QueueView(val q: QueueEntity, val standing: Standing, val items: List<DownloadEntity> = emptyList(), val nowMinute: Int = 0) {
    /** Bytes still to come, of those whose size is known. */
    val left: Long get() = items.sumOf { (it.size - it.done).coerceAtLeast(0) }
    val open: Boolean get() = standing is Standing.Open
}

/** [queues] with what is left in each, as they stand at [now]. */
internal fun viewsOf(queues: List<QueueEntity>, items: List<DownloadEntity>, now: Calendar): List<QueueView> {
    val minute = now.get(Calendar.HOUR_OF_DAY) * 60 + now.get(Calendar.MINUTE)
    val inside = QueueRules.inOrder(items.filter { it.queueId != null && it.state != DownloadState.DONE }.sortedBy { it.addedAt }, queues).groupBy { it.queueId }
    return queues.map { QueueView(it, QueueRules.standing(it, now), inside[it.id].orEmpty(), minute) }
}

class QueuesViewModel(private val g: Graph) : ViewModel() {
    /** The hours go by while the screen is open. */
    private val ticks = flow {
        while (true) {
            emit(Unit)
            delay(TICK_MS)
        }
    }

    /** Every queue, the main one first; null until the downloads were read. */
    val queues: StateFlow<List<QueueView>?> = combine(g.queues.list, g.downloads.read, ticks) { list, items, _ ->
        items?.let { viewsOf(list, it, Calendar.getInstance()) }
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    fun start(q: QueueEntity) = g.scope.launch { g.queues.start(q.id) }
    fun stop(q: QueueEntity) = g.scope.launch { g.queues.stop(q.id) }

    /** Queue [id] as [edit] makes it, from now on. */
    fun change(id: Long, edit: (QueueEntity) -> QueueEntity) = g.scope.launch { g.queues.change(id, edit) }

    /** A new queue called [name], to start by itself at night; [made] is told its id. */
    fun add(name: String, made: (Long) -> Unit) = viewModelScope.launch {
        made(g.queues.add(QueueEntity(name = name, timed = true, stops = true)))
    }

    suspend fun order(ids: List<Long>) = g.queues.reorder(ids)

    suspend fun orderInside(queue: Long, ids: List<Long>) = g.downloads.reorder(queue, ids).join()

    class Removed(val queue: QueueEntity, val undo: () -> Unit)

    private val _removed = Channel<Removed>(Channel.BUFFERED)

    /** Queues removed, to be said on the list with their Undo. */
    val removed: Flow<Removed> = _removed.receiveAsFlow()

    /** Queue [v] gone; its downloads go to the main one. */
    fun remove(v: QueueView) = g.scope.launch {
        val had = v.items.map { it.id }
        g.queues.remove(v.q.id)
        _removed.trySend(Removed(v.q) { g.scope.launch { g.queues.putBack(v.q, had) } })
    }

    /** Downloads [ids] out of every queue: they run as soon as they may. */
    fun takeOut(ids: List<Long>) = g.downloads.setQueue(ids, ke.co.kavangi.dannex.queues.Queues.NONE)

    private companion object {
        const val TICK_MS = 15_000L
    }
}
