package ke.co.kavangi.dannex.torrent

import ke.co.kavangi.dannex.naming.MediaKinds

data class TorrentFile(
    val index: Int,
    /** Its path inside the torrent (`Folder/Episode 1.mkv`). */
    val path: String,
    val size: Long,
    val done: Long = 0,
    val wanted: Boolean = true,
) {
    val name: String get() = path.substringAfterLast('/')
    val playable: Boolean get() = MediaKinds.isPlayable(name)
}

/** Where a torrent stands, in the words the list shows. */
enum class TorrentPhase { METADATA, CHECKING, DOWNLOADING, SEEDING, COMPLETE, PAUSED, WAITING_WIFI, ERROR, MOVING }

data class TorrentView(
    val hash: String,
    val name: String,
    val phase: TorrentPhase,
    /** Bytes of the files chosen, and of them saved. */
    val size: Long,
    val done: Long,
    val downSpeed: Long,
    val upSpeed: Long,
    val seeds: Int,
    val peers: Int,
    val files: List<TorrentFile>,
    val dir: String,
    val addedAt: Long,
    val error: String? = null,
    /** The file being played while it downloads, if one is. */
    val streaming: Int? = null,
) {
    val active: Boolean get() = phase in setOf(TorrentPhase.METADATA, TorrentPhase.CHECKING, TorrentPhase.DOWNLOADING, TorrentPhase.SEEDING)
    val progress: Float get() = if (size > 0) (done.toFloat() / size).coerceIn(0f, 1f) else 0f
}

/** What a .torrent (or a magnet link's metadata) holds, before it is added. */
class TorrentMeta(
    val hash: String,
    val name: String,
    val bytes: ByteArray,
    val files: List<TorrentFile>,
    val magnet: String?,
) {
    val size: Long get() = files.sumOf { it.size }
}

/**
 * Which pieces a played file needs first: its first pieces (a video's header) and its last
 * (an MP4's index, an MKV's cues) before anything, then a window ahead of where the player
 * reads, nearest first. Pure, tested without libtorrent.
 */
object StreamPlanner {
    data class Plan(val head: IntRange, val tail: IntRange, val ahead: IntRange)

    fun plan(firstPiece: Int, lastPiece: Int, readPiece: Int, pieceLength: Int, aheadBytes: Long = 16L shl 20): Plan {
        if (lastPiece < firstPiece) return Plan(IntRange.EMPTY, IntRange.EMPTY, IntRange.EMPTY)
        val count = lastPiece - firstPiece + 1
        // About 2 MB at each end, never less than one piece, never more than the file.
        val edge = ((2L shl 20) / pieceLength.coerceAtLeast(1)).toInt().coerceIn(1, count)
        val head = firstPiece until (firstPiece + edge).coerceAtMost(lastPiece + 1)
        val tail = (lastPiece - edge + 1).coerceAtLeast(firstPiece)..lastPiece
        val cursor = readPiece.coerceIn(firstPiece, lastPiece)
        val window = (aheadBytes / pieceLength.coerceAtLeast(1)).toInt().coerceAtLeast(2)
        val ahead = cursor..(cursor + window - 1).coerceAtMost(lastPiece)
        return Plan(head, tail, ahead)
    }

    /** Deadlines (ms) for [pieces], nearest first: the player needs the first one soonest. */
    fun deadlines(pieces: IntRange, stepMs: Int = 150): List<Pair<Int, Int>> =
        pieces.mapIndexed { i, p -> p to (i + 1) * stepMs }

    /**
     * What has come of a file, in [buckets] equal parts (for the player's seek bar): each the
     * share of its pieces present.
     */
    fun availability(have: (Int) -> Boolean, firstPiece: Int, lastPiece: Int, buckets: Int): FloatArray {
        val out = FloatArray(buckets)
        if (lastPiece < firstPiece || buckets <= 0) return out
        val count = lastPiece - firstPiece + 1
        for (b in 0 until buckets) {
            val from = firstPiece + (b.toLong() * count / buckets).toInt()
            val to = (firstPiece + ((b + 1).toLong() * count / buckets).toInt() - 1).coerceAtLeast(from)
            var got = 0
            for (p in from..to) if (have(p)) got++
            out[b] = got.toFloat() / (to - from + 1)
        }
        return out
    }
}
