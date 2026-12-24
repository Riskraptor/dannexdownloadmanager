package ke.co.kavangi.dannex.share

import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.naming.VideoPages
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Request
import java.util.concurrent.TimeUnit
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.ShareBody

/** What was shared or typed: a link (with the words around it), or a .torrent file's bytes. */
data class Payload(
    val title: String? = null,
    val text: String? = null,
    val url: String? = null,
    val torrent: ByteArray? = null,
    val torrentName: String? = null,
    /** Files shared by another app (any kind, several at once): sent to a computer. */
    val files: List<android.net.Uri> = emptyList(),
    /**
     * Handed over by a link a browser opened ([BrowserLink]): any web page may open one, so the
     * sheet always waits for a tap.
     */
    val fromBrowser: Boolean = false,
) {
    val isFiles: Boolean get() = files.isNotEmpty() && torrent == null
    /** The address in it, found as the desktop finds it. */
    val link: String? get() = Links.pick(title, text, url)
    val isTorrent: Boolean get() = torrent != null || link?.let(Links::isMagnet) == true

    override fun equals(other: Any?) = other is Payload && other.title == title && other.text == text &&
        other.url == url && other.torrentName == torrentName && (other.torrent?.size ?: -1) == (torrent?.size ?: -1) &&
        other.fromBrowser == fromBrowser

    override fun hashCode() = (title + text + url + torrentName).hashCode()
}

/** How sending it went. */
sealed interface Sent {
    /** On the phone: a download ([id]) or a torrent ([hash]); [existing] when it already was (not added twice). */
    data class OnPhone(val id: Long? = null, val hash: String? = null, val existing: Boolean = false) : Sent

    /** A file named [name] is already in [folder]: keep both, replace it, or skip (asked; Settings → Saving). */
    data class NameTaken(val name: String, val folder: String) : Sent

    /** A file named [name] was already there, and Settings says to skip such downloads. */
    data class Skipped(val name: String) : Sent

    /**
     * On computer [name]; [quality] the video's when it is one, [pending] while DDM reads a
     * torrent; [look] a post it looks up now or the [torrent] it reads, followed in
     * [ke.co.kavangi.dannex.remote.PostLooks].
     */
    data class OnComputer(
        val name: String,
        val quality: String? = null,
        val pending: Boolean = false,
        val look: String? = null,
        val torrent: Boolean = false,
    ) : Sent

    /** A video page: which quality? (then [Sender.toComputer] again with it). */
    data object NeedsQuality : Sent

    /** The computer can't be reached now: it waits on the phone and goes when it answers. */
    data class Waiting(val name: String) : Sent

    data class Failed(val failure: Failure) : Sent
}

/** Sends a link or a torrent to the phone's own downloads or to a paired computer's DDM. */
class Sender(private val g: Graph) {

    /** Where a short link leads (its redirects followed), or null when it can't be told. */
    private suspend fun expand(url: String): String? = withContext(Dispatchers.IO) {
        runCatching {
            val client = g.client.base.newBuilder().followRedirects(true).followSslRedirects(true)
                .callTimeout(8, TimeUnit.SECONDS).build()
            val req = Request.Builder().url(url).header("User-Agent", Downloads.userAgentOf(g.context)).build()
            client.newCall(req).execute().use { it.request.url.toString() }
        }.getOrNull()?.takeIf { it != url && Links.downloadable(it) }
    }

    /** Download it on the phone; [duplicates] answers a name already taken (Settings' choice when null). */
    suspend fun toPhone(p: Payload, folderUri: String? = null, duplicates: Duplicates? = null, queueId: Long? = null): Sent {
        val torrent = p.torrent
        if (torrent != null) {
            val meta = g.torrents.inspect(torrent) ?: return Sent.Failed(Failure.NOT_A_TORRENT)
            return Sent.OnPhone(hash = g.torrents.add(meta))
        }
        val link = p.link ?: return Sent.Failed(Failure.NO_LINK)
        if (Links.isMagnet(link)) {
            val hash = g.torrents.addMagnet(link) ?: return Sent.Failed(Failure.NOT_A_TORRENT)
            return Sent.OnPhone(hash = hash)
        }
        if (!Links.isHttp(link)) return Sent.Failed(Failure.UNSUPPORTED)
        return when (val a = g.downloads.add(link, title = p.title?.takeIf { it.isNotBlank() }, referer = null, folderUri = folderUri, duplicates = duplicates, queueId = queueId)) {
            is Added.New -> Sent.OnPhone(id = a.id)
            is Added.Existing -> Sent.OnPhone(id = a.id, existing = true)
            is Added.NameTaken -> Sent.NameTaken(a.name, a.folder)
            is Added.Skipped -> Sent.Skipped(a.name)
        }
    }

    /**
     * Send to computer [id]: a .torrent's bytes, or the link (as a share, so DDM finds the link in
     * the words and names a video by its title). A video page without [quality] answers
     * [Sent.NeedsQuality].
     */
    suspend fun toComputer(
        id: String,
        p: Payload,
        quality: String? = null,
        category: String? = null,
        start: Boolean = true,
        queue: String? = null,
    ): Sent {
        val name = g.computers.list.value.firstOrNull { it.caSha256 == id }?.name ?: return Sent.Failed(Failure.NOT_PAIRED)
        val torrent = p.torrent
        // What was sent, as a try again sends it (a .torrent file: its name alone).
        var body = ShareBody(title = p.torrentName.orEmpty())
        val r = if (torrent != null) {
            g.computers.torrent(id, torrent, category, queue, start)
        } else {
            val given = p.link ?: return Sent.Failed(Failure.NO_LINK)
            // A short share link (TikTok's vm.tiktok.com/…): followed here to the video's page,
            // which DDM on the computer recognises and downloads as a video.
            val link = if (VideoPages.isShortLink(given)) expand(given) ?: given else given
            body = ShareBody(
                title = p.title.orEmpty(), text = p.text.orEmpty(), url = link,
                quality = quality.orEmpty(), category = category.orEmpty(), start = start,
            )
            if (queue != null && !start) g.computers.add(id, link, category, queue, start)
            else g.computers.share(id, body)
        }
        // A post the computer looks up now, or a torrent it reads: what comes of it is followed
        // and said.
        (r as? RemoteResult.Ok)?.let { g.postLooks.follow(id, name, it.value, body) }
        return when (r) {
            is RemoteResult.Ok -> when {
                r.value.video && quality.isNullOrEmpty() -> Sent.NeedsQuality
                else -> r.value.let { a ->
                    Sent.OnComputer(name, a.quality, a.pending, a.look ?: a.torrent, torrent = a.look == null && a.torrent != null)
                }
            }
            is RemoteResult.Err -> when (r.failure) {
                Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.REMOTE_OFF ->
                    if (torrent == null) Sent.Waiting(name) else Sent.Failed(r.failure)
                else -> Sent.Failed(r.failure)
            }
        }
    }
}
