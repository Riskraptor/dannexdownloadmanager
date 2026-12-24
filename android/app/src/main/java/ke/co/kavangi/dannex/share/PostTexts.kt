package ke.co.kavangi.dannex.share

import android.content.res.Resources
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.remote.PostLook
import ke.co.kavangi.dannex.remote.PostLooks
import ke.co.kavangi.dannex.remote.PostState
import ke.co.kavangi.dannex.remote.PostReason

/** What a post's look-up on a computer came to, or a torrent it was sent, in words: the share
 *  sheet's and the notification's. */
object PostTexts {

    /** Its photos and videos were added there (a state this app doesn't know, with items, too). */
    fun found(a: PostLook): Boolean =
        a.state == PostState.FOUND || (a.items > 0 && a.state != PostState.NOTHING && a.state != PostState.FAILED)

    /** It was read and holds nothing to save (else it couldn't be read). */
    fun nothing(a: PostLook): Boolean = a.state == PostState.NOTHING

    /** "3 photos and 2 videos", "5 photos", "1 video"; "4 files" when it has neither (sounds). */
    fun what(res: Resources, a: PostLook): String {
        val photos = res.getQuantityString(R.plurals.post_photos, a.photos, a.photos)
        val videos = res.getQuantityString(R.plurals.post_videos, a.videos, a.videos)
        return when {
            a.photos > 0 && a.videos > 0 -> res.getString(R.string.post_photos_and_videos, photos, videos)
            a.photos > 0 -> photos
            a.videos > 0 -> videos
            else -> res.getQuantityString(R.plurals.post_items, a.items, a.items)
        }
    }

    /** The headline: downloading (or queued) there, nothing to save, or it couldn't be read. */
    fun headline(res: Resources, f: PostLooks.Followed): String {
        val a = f.answer
        if (f.torrent) {
            return res.getString(
                when {
                    found(a) && a.started -> R.string.torrent_on_computer
                    found(a) -> R.string.torrent_on_computer_queued
                    a.reason == PostReason.EXISTS -> R.string.torrent_there
                    else -> R.string.torrent_failed
                },
                f.name,
            )
        }
        return when {
            found(a) && a.started -> res.getString(R.string.post_found, what(res, a), f.name)
            found(a) -> res.getString(R.string.post_found_queued, what(res, a), f.name)
            nothing(a) -> res.getString(R.string.post_nothing)
            else -> res.getString(R.string.post_failed, f.name)
        }
    }

    /** Why nothing was saved, in plain words with what to do; null once found. */
    fun reason(res: Resources, f: PostLooks.Followed): String? {
        if (found(f.answer)) return null
        if (f.torrent) {
            return when (f.answer.reason) {
                PostReason.EXISTS -> res.getString(R.string.torrent_why_exists)
                PostReason.TIMEOUT -> res.getString(R.string.torrent_why_timeout)
                PostReason.STOPPED -> res.getString(R.string.post_why_stopped, f.name)
                else -> res.getString(R.string.torrent_why_error)
            }
        }
        return when (f.answer.reason) {
            PostReason.SIGN_IN -> res.getString(R.string.post_why_sign_in, f.name)
            PostReason.REMOVED -> res.getString(R.string.post_why_removed)
            PostReason.EMPTY -> res.getString(R.string.post_why_empty)
            PostReason.REFUSED -> res.getString(R.string.post_why_refused)
            PostReason.TIMEOUT -> res.getString(R.string.post_why_timeout)
            PostReason.NO_HELPER -> res.getString(R.string.post_why_no_helper, f.name)
            PostReason.STOPPED -> res.getString(R.string.post_why_stopped, f.name)
            else -> res.getString(R.string.post_why_error)
        }
    }

    /** What the post or the torrent is called: its name on the computer, else the title it was
     *  shared with, a magnet link's own name, else its address. */
    fun name(f: PostLooks.Followed): String =
        f.answer.title?.takeIf { it.isNotBlank() } ?: f.share.title.takeIf { it.isNotBlank() }
            ?: f.link.takeIf { f.torrent }?.let(Links::magnetName) ?: f.link

    /** Sending it again may help: not when its files are there already. */
    fun again(f: PostLooks.Followed): Boolean = !found(f.answer) && f.answer.reason != PostReason.EXISTS

    /** The page to open it in: a post's, never a torrent's. */
    fun page(f: PostLooks.Followed): String? =
        f.link.takeIf { !f.torrent && (it.startsWith("https://") || it.startsWith("http://")) }
}
