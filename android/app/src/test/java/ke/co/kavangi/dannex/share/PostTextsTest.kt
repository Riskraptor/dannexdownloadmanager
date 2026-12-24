package ke.co.kavangi.dannex.share

import android.content.res.Resources
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.PostLook
import ke.co.kavangi.dannex.remote.PostLooks
import ke.co.kavangi.dannex.remote.PostReason
import ke.co.kavangi.dannex.remote.PostState
import ke.co.kavangi.dannex.remote.ShareBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the share sheet and the notification say of a post's look-up, in words. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = android.app.Application::class)
class PostTextsTest {
    private val res: Resources = ApplicationProvider.getApplicationContext<android.app.Application>().resources
    private val share = ShareBody(title = "", text = "Look https://www.instagram.com/p/abc/", url = "https://www.instagram.com/p/abc/")

    private fun f(answer: PostLook) = PostLooks.Followed("a1", "Studio PC", "ab12", share, answer.copy(look = "ab12"))

    @Test
    fun found_says_what_and_where() {
        val both = f(PostLook(state = PostState.FOUND, items = 5, photos = 4, videos = 1, started = true, title = "Amani K - Hills"))
        assertEquals("Downloading 4 photos and 1 video on Studio PC", PostTexts.headline(res, both))
        assertNull("found: no reason", PostTexts.reason(res, both))
        assertEquals("Amani K - Hills", PostTexts.name(both))
        val queued = f(PostLook(state = PostState.FOUND, items = 1, videos = 1))
        assertEquals("1 video waiting in Studio PC's queue", PostTexts.headline(res, queued))
        assertEquals("sounds only: files", "Downloading 2 files on Studio PC",
            PostTexts.headline(res, f(PostLook(state = PostState.FOUND, items = 2, started = true))))
        // A state a newer DDM may add, with items: taken as found.
        assertTrue(PostTexts.found(PostLook(state = "added", items = 3)))
        assertFalse(PostTexts.found(PostLook(state = PostState.NOTHING, items = 3)))
    }

    @Test
    fun nothing_or_failed_says_why_and_what_to_do() {
        val reasons = mapOf(
            PostReason.SIGN_IN to res.getString(R.string.post_why_sign_in, "Studio PC"),
            PostReason.REMOVED to res.getString(R.string.post_why_removed),
            PostReason.EMPTY to res.getString(R.string.post_why_empty),
            PostReason.REFUSED to res.getString(R.string.post_why_refused),
            PostReason.TIMEOUT to res.getString(R.string.post_why_timeout),
            PostReason.NO_HELPER to res.getString(R.string.post_why_no_helper, "Studio PC"),
            PostReason.STOPPED to res.getString(R.string.post_why_stopped, "Studio PC"),
            PostReason.ERROR to res.getString(R.string.post_why_error),
            // One a newer DDM may send: said as an error, never left blank.
            "too-old" to res.getString(R.string.post_why_error),
            null to res.getString(R.string.post_why_error),
        )
        for ((reason, words) in reasons) {
            assertEquals(reason.toString(), words, PostTexts.reason(res, f(PostLook(state = PostState.FAILED, reason = reason))))
        }
        assertTrue(PostTexts.reason(res, f(PostLook(state = PostState.NOTHING, reason = PostReason.SIGN_IN)))!!.contains("Studio PC"))
        assertEquals("Nothing to save in this post", PostTexts.headline(res, f(PostLook(state = PostState.NOTHING, reason = PostReason.EMPTY))))
        assertEquals("Studio PC couldn't read this post", PostTexts.headline(res, f(PostLook(state = PostState.FAILED, reason = PostReason.REFUSED))))
    }

    @Test
    fun a_post_is_named_by_the_computer_then_as_shared_then_by_its_address() {
        assertEquals("Amani K - Hills", PostTexts.name(f(PostLook(title = "Amani K - Hills"))))
        assertEquals(share.url, PostTexts.name(f(PostLook(title = " "))))
        val titled = PostLooks.Followed("a1", "Studio PC", "ab12", share.copy(title = "Hills trip"))
        assertEquals("Hills trip", PostTexts.name(titled))
    }

    private val magnet = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel"

    private fun t(answer: PostLook, share: ShareBody = ShareBody(url = magnet)) =
        PostLooks.Followed("a1", "Studio PC", "t1", share, answer.copy(look = "t1"), torrent = true)

    @Test
    fun a_torrent_says_where_it_is_or_why_not() {
        val runs = t(PostLook(state = PostState.FOUND, items = 1, started = true, title = "Sintel (2010)"))
        assertEquals("Downloading on Studio PC", PostTexts.headline(res, runs))
        assertEquals("Sintel (2010)", PostTexts.name(runs))
        assertEquals("Waiting in Studio PC's queue", PostTexts.headline(res, t(PostLook(state = PostState.FOUND, items = 1))))
        val there = t(PostLook(state = PostState.NOTHING, reason = PostReason.EXISTS))
        assertEquals("Its files are already on Studio PC", PostTexts.headline(res, there))
        assertEquals(res.getString(R.string.torrent_why_exists), PostTexts.reason(res, there))
        assertFalse("sending it again changes nothing", PostTexts.again(there))
        val alone = t(PostLook(state = PostState.FAILED, reason = PostReason.TIMEOUT))
        assertEquals("Studio PC couldn't add this torrent", PostTexts.headline(res, alone))
        assertEquals(res.getString(R.string.torrent_why_timeout), PostTexts.reason(res, alone))
        assertTrue(PostTexts.again(alone))
        assertEquals("the magnet link's own name", "Sintel", PostTexts.name(alone))
        assertEquals(res.getString(R.string.torrent_why_error), PostTexts.reason(res, t(PostLook(state = PostState.FAILED, reason = "too-new"))))
    }

    @Test
    fun a_torrent_is_no_page_to_open() {
        val link = ShareBody(url = "https://films.example/sintel.torrent")
        assertNull(PostTexts.page(t(PostLook(), link)))
        assertEquals(share.url, PostTexts.page(f(PostLook())))
        // A .torrent file has no link: its notification goes by the look-up's id.
        val file = t(PostLook(), ShareBody(title = "sintel.torrent"))
        assertEquals("t1", file.key)
        assertEquals("sintel.torrent", PostTexts.name(file))
        assertEquals(magnet, t(PostLook()).key)
    }
}
