package ke.co.kavangi.dannex.data

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.PrimaryKey

/**
 * A computer this phone paired with. Its identity is its DDM's certificate authority (the
 * SHA-256 of its DER, as the pairing QR code pins it): the same computer paired again replaces
 * its row, and the authority is all this phone trusts for it.
 */
@Entity(tableName = "computers")
data class ComputerEntity(
    @PrimaryKey val caSha256: String,
    /** As the person calls it: the computer's own name at first, renamable. */
    val name: String,
    /** Its last known address and port (the pairing link's, then the local network's answer). */
    val host: String,
    val port: Int,
    /** The authority's certificate (DER): the only one trusted for this computer. */
    val caDer: ByteArray,
    /** This phone's id on that computer (what Options → Remote lists). */
    val deviceId: String,
    /** The token, encrypted with a key that never leaves the Android Keystore. */
    val tokenCipher: String,
    val tokenIv: String,
    val pairedAt: Long,
    val lastSeen: Long,
    /** Its DDM's iroh id (the pairing link's `node`): how it is reached from anywhere. */
    val nodeId: String? = null,
    /** Its DDM's id (pairing's `computer`, its mDNS records' `id`). */
    val computerId: String? = null,
    /** This phone's own NodeId was given to it (pairing or `POST /api/node`): it lets the phone in from anywhere. */
    val nodeSent: Boolean = false,
) {
    override fun equals(other: Any?): Boolean =
        other is ComputerEntity && other.caSha256 == caSha256 && other.name == name && other.host == host &&
            other.port == port && other.deviceId == deviceId && other.tokenCipher == tokenCipher &&
            other.lastSeen == lastSeen && other.nodeId == nodeId && other.computerId == computerId && other.nodeSent == nodeSent

    override fun hashCode(): Int = caSha256.hashCode()
}

/** Where a phone download stands. */
enum class DownloadState {
    /** Waiting for its turn (files at once). */
    QUEUED,

    /** Transferring now. */
    RUNNING,

    /** Waiting for the network it may use (Wi-Fi only) or for any network. */
    WAITING,

    /** Paused by the person. */
    PAUSED,

    /** Complete, its file saved. */
    DONE,

    /** Failed after its retries; [DownloadEntity.error] says why. */
    ERROR,
}

/** A download made on the phone itself, from an address or sent by a paired computer. */
@Entity(tableName = "downloads")
data class DownloadEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val url: String,
    /** Where the address led after redirects (what the parts are asked from). */
    val finalUrl: String? = null,
    /** The page it came from (a share's), sent as the Referer and used for its title. */
    val referer: String? = null,
    /** Cookies given with a share, sent with every request for it. */
    val cookies: String? = null,
    /** A title given with it (a shared page's), for its name. */
    val title: String? = null,
    /** Its file's name (the server's once it answered). */
    val fileName: String,
    /** The folder (a path) its part file and finished file are written to. */
    val dir: String,
    /** A folder chosen in Settings that has no path: the finished file is copied there. */
    val treeUri: String? = null,
    /** Size in bytes; -1 while unknown. */
    val size: Long = -1,
    /** Bytes saved so far (persisted every few seconds while it runs). */
    val done: Long = 0,
    @ColumnInfo(defaultValue = "QUEUED") val state: DownloadState = DownloadState.QUEUED,
    val error: String? = null,
    /** Its parts' progress (JSON, `Segments`), so a stop, a crash or a reboot resumes exactly. */
    val segments: String = "[]",
    /** ETag or Last-Modified: a resume asks only while the file on the server is the same. */
    val validator: String? = null,
    /** The server takes byte ranges: several connections, and resume. */
    val resumable: Boolean = false,
    val mime: String? = null,
    val addedAt: Long = System.currentTimeMillis(),
    val finishedAt: Long? = null,
    /** A paired computer's authority, for a file it sent (`sentId` is its offer's id). */
    val computerId: String? = null,
    val sentId: String? = null,
    /** The finished file's content address (to open, share, install). */
    val contentUri: String? = null,
    /** Retries spent since the last success. */
    val retries: Int = 0,
    /** A file the computer put in its outbox for this phone: acknowledged once saved. */
    val outboxId: String? = null,
    /**
     * Where the finished file goes when its part is written elsewhere: Movies, Music, Pictures
     * and Documents take only their own kinds of file on Android 11 and later, so a video's part
     * is written in Download/Dannex and the finished file moved into Movies/Dannex.
     */
    val destDir: String? = null,
    /** The part's document, written straight into a picked folder without a path (a memory card's). */
    val partUri: String? = null,
    /** It takes the place of a file of its name already in its folder (Replace was chosen). */
    @ColumnInfo(defaultValue = "0") val replace: Boolean = false,
    /** The folder inside its folder a computer sent it in ("Photos/2024"), kept on the phone. */
    val subfolder: String? = null,
    /** The browser's User-Agent it was asked with, sent with every request for it (null: DDM's own). */
    val userAgent: String? = null,
    /** The queue it waits in (`queues`); null: none, it runs as soon as it may. */
    val queueId: Long? = null,
    /** Its place in its queue, from 0. */
    @ColumnInfo(defaultValue = "0") val queueOrder: Int = 0,
    /** The video's page it was found on: its addresses are looked up there again once they expire. */
    val page: String? = null,
    /**
     * What it is made of when that isn't one file at [url]: a video's picture and sound, or a
     * stream's pieces (JSON, `video/Media.kt`); null for a plain file.
     */
    val media: String? = null,
    /** The person (or the page) named it: the server's name doesn't take its place. */
    @ColumnInfo(defaultValue = "0") val ownName: Boolean = false,
    /** When the person took it off the list: really gone a few seconds later, unless undone; null: on it. */
    val removedAt: Long? = null,
    /** Taken off with its finished file. */
    @ColumnInfo(defaultValue = "0") val removeFile: Boolean = false,
    /** From a private tab: once it is done, nothing is kept of where it came from ([forgotten]). */
    @ColumnInfo(defaultValue = "0") val privately: Boolean = false,
) {
    /** Finished: a private tab's is without the page, the title and the sign-in it was given. */
    fun forgotten(): DownloadEntity =
        if (privately) copy(finalUrl = null, referer = null, cookies = null, title = null, page = null) else this
}

/** A torrent on the phone: what libtorrent needs to take it up again after a restart. */
@Entity(tableName = "torrents")
data class TorrentEntity(
    /** The info hash (v1, hex), or the magnet link's while its metadata is looked up. */
    @PrimaryKey val infoHash: String,
    val name: String,
    val magnet: String? = null,
    /** The .torrent's metadata once known, so it starts again without asking peers for it. */
    val metadata: ByteArray? = null,
    /** libtorrent's resume data: which pieces are already here. */
    val resumeData: ByteArray? = null,
    /** Where its files are saved (a path). */
    val dir: String,
    val paused: Boolean = false,
    /** Files to download, by index ("1" wanted, "0" skipped); empty: all. */
    val wanted: String = "",
    val addedAt: Long = System.currentTimeMillis(),
    val finishedAt: Long? = null,
) {
    override fun equals(other: Any?): Boolean =
        other is TorrentEntity && other.infoHash == infoHash && other.name == name && other.paused == paused &&
            other.wanted == wanted && other.finishedAt == finishedAt && other.dir == dir

    override fun hashCode(): Int = infoHash.hashCode()
}

/** Where the person left a file in the player, to resume it there. */
@Entity(tableName = "playback")
data class PlaybackEntity(
    /** The media's key: its address (content://, file://, ddm-torrent://, ddm-remote://). */
    @PrimaryKey val key: String,
    val title: String,
    val positionMs: Long,
    val durationMs: Long,
    val updatedAt: Long,
)

/** A file this phone sends to a paired computer (resumable: the computer says what it has). */
@Entity(tableName = "uploads")
data class UploadEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val computerId: String,
    /** Where the file is read from (a content address kept readable, or a copy in the app's cache). */
    val uri: String,
    val name: String,
    val size: Long,
    val mime: String,
    /** Its id on the computer, once started there. */
    val remoteId: String? = null,
    val sent: Long = 0,
    @ColumnInfo(defaultValue = "QUEUED") val state: DownloadState = DownloadState.QUEUED,
    val error: String? = null,
    /** A copy made for it (a shared file that can't be read later): deleted once sent. */
    val copy: Boolean = false,
    val addedAt: Long = System.currentTimeMillis(),
    val finishedAt: Long? = null,
    /** Where the computer saved it, when it said (shown as "Saved on <PC> in <folder>"). */
    val savedIn: String? = null,
    /** The file's SHA-256 (lowercase hex), read once before it goes (while it is copied, for a
     *  shared file): the computer checks the whole file against it. */
    val sha256: String? = null,
    /** A folder sent as a folder: the one this file is in, relative, starting with the folder's
     *  name (`Trip/Day 1`). */
    val folder: String? = null,
    /** Files sent together (several chosen at once, a folder): their id, and how many they are. */
    val batch: String? = null,
    @ColumnInfo(defaultValue = "0") val batchFiles: Int = 0,
    /** Times it came whole on the computer but not the same (`422 checksum-mismatch`): sent
     *  again from the start once, then it stops and says so. */
    @ColumnInfo(defaultValue = "0") val damaged: Int = 0,
)

/**
 * An item a paired computer's outbox offered this phone, once taken (a file saved, a link handed
 * to the downloads, a file removed before it was saved): never taken again while the computer
 * still lists it (its "received" was lost, or the computer offers it again before hearing it).
 */
@Entity(tableName = "taken", primaryKeys = ["computer", "item"])
data class TakenEntity(
    /** The computer's authority (`ComputerEntity.caSha256`). */
    val computer: String,
    /** The item's id in the computer's outbox. */
    val item: String,
    val at: Long,
)
