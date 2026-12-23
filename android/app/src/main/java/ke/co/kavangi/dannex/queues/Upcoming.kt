package ke.co.kavangi.dannex.queues

import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.torrent.TorrentPhase
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged

/**
 * What is to come beside what runs now: the queue whose hour is next, how many wait for
 * something and how many were paused. Said on the home screen's widget and in the transfers'
 * notification.
 */
data class Upcoming(val next: NextUp? = null, val waiting: Int = 0, val paused: Int = 0) {
    companion object {
        fun now(g: Graph): Upcoming {
            val items = g.downloads.items.value
            val torrents = g.torrents.torrents.value
            return Upcoming(
                next = g.queues.nextUp(items),
                waiting = items.count { it.state == DownloadState.WAITING || it.state == DownloadState.QUEUED } +
                    torrents.count { it.phase == TorrentPhase.WAITING_WIFI },
                paused = items.count { it.state == DownloadState.PAUSED } + torrents.count { it.phase == TorrentPhase.PAUSED },
            )
        }

        fun of(g: Graph): Flow<Upcoming> = combine(g.downloads.items, g.torrents.torrents, g.queues.list) { _, _, _ -> now(g) }.distinctUntilChanged()
    }
}
