package ke.co.kavangi.dannex.remote

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement

/**
 * The desktop's remote control API, as `crates/remote/src/http.rs` serves it and
 * `docs/automation-api.schema.json` types it (`ListAnswer`, `DownloadInfo`, `QueueInfo`,
 * `CategoryInfo`, `AddAnswer`, `ActAnswer`, `ErrorAnswer`).
 */
val RemoteJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
    coerceInputValues = true
}

/** `POST /api/pair`: the code, this phone's name, and its iroh NodeId when the tunnel runs. */
@Serializable
data class PairBody(val code: String, val name: String, val node: String? = null)

/**
 * `POST /api/pair`'s answer: this phone's token, its own id and name on that computer, the
 * computer's DDM id (its mDNS records' `id`) and its iroh NodeId (reach from anywhere).
 */
@Serializable
data class PairAnswer(val token: String, val id: String, val name: String = "", val computer: String? = null, val node: String? = null)

/** `POST /api/node`: this phone's NodeId for a computer paired before it had one; answers DDM's. */
@Serializable
data class NodeBody(val node: String)

@Serializable
data class NodeAnswer(val node: String? = null)

/** Every error: `{"error": "…", "code": "…"}` (a wrong code adds `left`). */
@Serializable
data class ApiError(val error: String = "", val code: String? = null, val left: Int? = null, val why: String? = null)

/** A download of the computer's list. */
@Serializable
data class DownloadInfo(
    val id: Long,
    val file: String,
    val url: String = "",
    val path: String = "",
    /** `Queued`, `Downloading`, `Stopped`, `Complete` or `Error` (the desktop's own words). */
    val status: String,
    val size: Long? = null,
    val downloaded: Long = 0,
    val speed: Long = 0,
    val added: String? = null,
    val category: String = "",
    val error: String? = null,
) {
    val isDone get() = status == Status.COMPLETE
    val isRunning get() = status == Status.DOWNLOADING
}

object Status {
    const val QUEUED = "Queued"
    const val DOWNLOADING = "Downloading"
    const val STOPPED = "Stopped"
    const val COMPLETE = "Complete"
    const val ERROR = "Error"
}

@Serializable
data class QueueInfo(val name: String, val running: Boolean = false, val ids: List<Long> = emptyList())

@Serializable
data class CategoryInfo(val key: String, val name: String = key)

/** A file the computer sent to this phone (Send to → Phone): saved from its own address. */
@Serializable
data class SentInfo(val id: String, val name: String, val size: Long = 0, val url: String)

/** `GET /api/list`. */
@Serializable
data class ListAnswer(
    val downloads: List<DownloadInfo> = emptyList(),
    val speed: Long = 0,
    val queues: List<QueueInfo> = emptyList(),
    val categories: List<CategoryInfo> = emptyList(),
    /** Free space where the computer's downloads go; null when unknown. */
    val free: Long? = null,
    val sent: List<SentInfo> = emptyList(),
)

@Serializable
data class AddBody(val url: String, val category: String? = null, val queue: String? = null, val start: Boolean = true)

/**
 * What adding answers: the download's `id`, `pending` while a torrent's files are read, or
 * `video` when a video page needs its quality (then `quality` once one was given). A social
 * site's post says `post`; DDM 2.3 and later give `look` when it looks the post up by itself:
 * what it finds there is asked with [RemoteClient.postLook] ([PostLooks]). `torrent` (2.5 and
 * later) is the same for a torrent DDM reads first: what came of it is asked and told as a post's.
 */
@Serializable
data class AddAnswer(
    val id: Long? = null,
    val pending: Boolean = false,
    val video: Boolean = false,
    val quality: String? = null,
    val post: Boolean = false,
    val look: String? = null,
    val torrent: String? = null,
)

/**
 * What a computer found in a post shared to it (`GET /api/share/{look}`, `event: post`;
 * `crates/ipc/src/phone.rs` `PostLook`): its photos and videos added there ([PostState.FOUND]),
 * or why nothing was ([PostReason]).
 */
@Serializable
data class PostLook(
    val look: String = "",
    val state: String = PostState.LOOKING,
    val items: Int = 0,
    val photos: Int = 0,
    val videos: Int = 0,
    /** Started now; false: they wait in the computer's queue. */
    val started: Boolean = false,
    /** The post's name, as its files are named on the computer ("author - words"). */
    val title: String? = null,
    /** Why nothing was saved ([PostReason]): not `why`, which marks DDM's error answers. */
    val reason: String? = null,
    /** Found, with more to come (DDM 2.4): what it found first was added; the whole post follows. */
    val more: Boolean = false,
)

object PostState {
    const val LOOKING = "looking"
    const val FOUND = "found"
    const val NOTHING = "nothing"
    const val FAILED = "failed"
}

/** Why a post gave nothing to save, or a torrent isn't in the list; a reason this app doesn't
 *  know reads as [ERROR]. */
object PostReason {
    const val SIGN_IN = "sign-in"
    const val REMOVED = "removed"
    const val EMPTY = "empty"

    /** A torrent whose files are in its folder already: the computer writes over none of them. */
    const val EXISTS = "exists"
    const val REFUSED = "refused"
    const val TIMEOUT = "timeout"
    const val NO_HELPER = "no-helper"
    const val ERROR = "error"

    /** The phone's own: the computer no longer knows the look-up (DDM was closed meanwhile). */
    const val STOPPED = "stopped"
}

@Serializable
data class ActBody(val action: String, val ids: List<Long>)

@Serializable
data class ActAnswer(val done: List<Long> = emptyList(), val skipped: List<JsonElement> = emptyList())

@Serializable
data class QueueBody(val name: String, val start: Boolean)

@Serializable
data class ShareBody(
    val title: String = "",
    val text: String = "",
    val url: String = "",
    val quality: String = "",
    val category: String = "",
    val start: Boolean = true,
)

@Serializable
data class SentDoneBody(val id: String)

/** `GET /api/texts`: the page's texts in a language (not used for this app's own words). */
@Serializable
data class TextsAnswer(val texts: Map<String, String> = emptyMap(), val lang: String = "en", val rtl: Boolean = false)

/** Why a request to a computer didn't do what was asked. */
enum class Failure {
    /** A wrong pairing code ([RemoteResult.Err.left] tries left). */
    WRONG_CODE,

    /** DDM shows no pairing code now. */
    NO_CODE,

    /** Pairing tried too soon after a wrong code. */
    TOO_SOON,

    /** The computer forgot this phone (unpaired in Options → Remote). */
    NOT_PAIRED,

    /** DDM is busy or closing (`no-answer`), or its remote control was turned off or moved. */
    BUSY,

    /** The remote control is off in DDM's Options. */
    REMOTE_OFF,

    /** DDM can't download that address. */
    UNSUPPORTED,

    /** Nothing to download in what was shared. */
    NO_LINK,

    /** Not a .torrent file. */
    NOT_A_TORRENT,

    /** A .torrent over 10 MB. */
    TOO_LARGE,

    /** No connection at all (another network, the computer asleep, DDM closed). */
    UNREACHABLE,

    /** Refused: something listens there, but not DDM's remote control (closed or off). */
    REFUSED,

    /** It answered with a certificate this phone doesn't trust for it (another DDM, or not DDM). */
    UNTRUSTED,

    /** The authority it gives isn't the one the pairing code pins. */
    CA_MISMATCH,

    /** Torrent search is off in DDM (`409 {"why":"search-off"}`). */
    SEARCH_OFF,

    /** The computer has no room for the file (`507 {"why":"no-space"}`). */
    NO_SPACE,

    /** The computer's DDM doesn't do that yet (an older version: 404 on the endpoint). */
    NOT_SUPPORTED,

    /** A file sent: the person at the computer is asked whether to take it (a very large one,
     *  or one that would nearly fill its drive) and hasn't answered yet (`503 waiting-for-ok`). */
    WAITING_FOR_OK,

    /** A file sent: the person at the computer said no (`403 refused`). */
    SAID_NO,

    /** A file sent came whole but not the same as on the phone (`422 checksum-mismatch`). */
    DAMAGED,

    /** Something else ([RemoteResult.Err.code] says what). */
    OTHER,
}

sealed interface RemoteResult<out T> {
    data class Ok<T>(val value: T) : RemoteResult<T>
    data class Err(val failure: Failure, val code: String? = null, val left: Int? = null, val status: Int = 0) :
        RemoteResult<Nothing>

    fun valueOrNull(): T? = (this as? Ok<T>)?.value
}

/** The failure an error answer's `code` names. */
fun failureOf(code: String?, status: Int): Failure = when (code) {
    "wrong-code" -> Failure.WRONG_CODE
    "no-code" -> Failure.NO_CODE
    "too-soon" -> Failure.TOO_SOON
    "not-paired" -> Failure.NOT_PAIRED
    "no-answer", "stopped" -> Failure.BUSY
    "remote-off" -> Failure.REMOTE_OFF
    "unsupported", "bad-address" -> Failure.UNSUPPORTED
    "no-link" -> Failure.NO_LINK
    "not-a-torrent" -> Failure.NOT_A_TORRENT
    "search-off" -> Failure.SEARCH_OFF
    "no-space" -> Failure.NO_SPACE
    "too-large" -> Failure.TOO_LARGE
    "too-many-uploads" -> Failure.BUSY
    "waiting-for-ok" -> Failure.WAITING_FOR_OK
    "refused" -> Failure.SAID_NO
    "checksum-mismatch" -> Failure.DAMAGED
    else -> when (status) {
        401 -> Failure.NOT_PAIRED
        410 -> Failure.NO_CODE
        413 -> Failure.TOO_LARGE
        404, 405, 501 -> Failure.NOT_SUPPORTED
        409 -> Failure.SEARCH_OFF
        507 -> Failure.NO_SPACE
        429 -> Failure.TOO_SOON
        503 -> Failure.BUSY
        else -> Failure.OTHER
    }
}
