package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.data.DownloadEntity
import okhttp3.OkHttpClient

/**
 * Downloads that aren't one file at one address (their row's `media`: a video's picture and
 * sound, a stream's pieces): fetched by another part of DDM, in the queue and under the rules of
 * all the others.
 */
interface OwnTransfers {
    /** Whether the videos on a web page can be looked for on this phone. */
    val looks: Boolean

    /** [item] as far as its file, as [Transfer.run] does; cancelled when it is paused. */
    suspend fun run(item: DownloadEntity, kit: TransferKit): Transfer.Outcome

    /**
     * Download [id] is to stop. One that can't be gone on with (a live recording) ends with what
     * came instead: true then, and it is left running until its file is there.
     */
    fun finish(id: Long): Boolean

    /** [item] left the list, or starts anew: what is kept for it beside its part goes. */
    fun forget(item: DownloadEntity)
}

/** What a transfer is given by the queue. */
class TransferKit(
    val http: OkHttpClient,
    val limiter: SpeedLimiter,
    val storage: DownloadFiles,
    val userAgent: String,
    val connections: Int,
    /** Bytes to leave free on the phone. */
    val minFree: Long,
    val inUse: suspend (dir: String) -> Set<String>,
    val report: (Live) -> Unit,
    val persist: suspend (DownloadEntity) -> Unit,
    val moves: () -> Int,
    val allowed: () -> Boolean,
)
