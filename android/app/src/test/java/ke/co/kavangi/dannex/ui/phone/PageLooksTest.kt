package ke.co.kavangi.dannex.ui.phone

import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Look
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.video.LookFailed
import ke.co.kavangi.dannex.video.Looker
import ke.co.kavangi.dannex.video.NewVideo
import ke.co.kavangi.dannex.video.PageAnswer
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageReading
import ke.co.kavangi.dannex.video.PageRef
import ke.co.kavangi.dannex.video.Ran
import ke.co.kavangi.dannex.video.Remembered
import ke.co.kavangi.dannex.video.ToolHome
import ke.co.kavangi.dannex.video.Tools
import ke.co.kavangi.dannex.video.VideoDesk
import ke.co.kavangi.dannex.video.Why
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.Collections
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger

/** Add several's video pages: looked at by the phone two at a time, saved with the usual choice; lists only opened. */
class PageLooksTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val added: MutableList<NewVideo> = Collections.synchronizedList(mutableListOf())
    private val asked: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private var answer: suspend (PageRef) -> PageAnswer = { video(it) }

    private fun video(p: PageRef): PageAnswer = PageReading.read(javaClass.getResource("/video/youtube.json")!!.readText(), p.url)!!

    private fun pages(sdk: Int = 34): PageLooks {
        val dir = tmp.newFolder()
        File(dir, Tools.ENGINE).writeText("x")
        File(dir, Tools.ENGINE_FILES).writeText("x")
        val looker = object : Looker {
            override suspend fun look(page: PageRef, media: PageMedia?, from: Int, to: Int): PageAnswer {
                asked += page.url
                return answer(page)
            }
        }
        val tools = Tools(ToolHome(dir, File(dir, "t"), File(dir, "c"), "1", "2026.12.12", sdk, true)) { _, _, _, _, _ -> Ran(0, ByteArray(0), "") }
        val desk = VideoDesk(looker, tools, Remembered(File(dir, "last")), { VideoQuality.ASK }, { _, _, _, _ -> true }, { Locale.ENGLISH }, { v ->
            added += v
            Added.New(added.size.toLong())
        })
        return PageLooks(desk)
    }

    private val talk = "https://www.youtube.com/watch?v=talkABC"
    private val list = "https://www.youtube.com/playlist?list=PL1"
    private val channel = "https://www.youtube.com/@someone"

    @Test
    fun a_video_page_shows_its_title_and_size_and_is_saved_with_the_usual_choice() = runBlocking {
        val p = pages()
        assertTrue(p.takes(talk))
        assertEquals(Look.State.LOOKING, p.first(talk).state)
        val l = p.look(talk)
        assertEquals(Look.State.VIDEO, l.state)
        assertEquals("A Talk", l.name)
        assertTrue("the usual choice's size", l.size > 0)
        assertTrue(l.usable)
        val saved = p.save(talk, 4, "content://tree/Videos", Duplicates.RENAME)
        assertEquals(1, saved.count { it is Added.New })
        val v = added.single()
        assertEquals(4L, v.queueId)
        assertEquals("content://tree/Videos", v.folderUri)
        assertEquals("as one tap on its sheet saves it", 1080, v.wanted.lines)
        assertEquals("A Talk.mp4", v.name)
        assertEquals("looked at once", 1, asked.size)
    }

    @Test
    fun a_channel_is_only_opened_never_looked_at_or_saved_here() = runBlocking {
        val p = pages()
        assertTrue(p.takes(channel))
        val l = p.look(channel)
        assertEquals(Look.State.LIST, l.state)
        assertFalse("never ticked", l.usable)
        assertTrue(p.save(channel, 1, null, Duplicates.RENAME).isEmpty())
        assertTrue(asked.isEmpty())
        assertTrue(added.isEmpty())
    }

    @Test
    fun a_playlist_found_on_a_video_s_address_says_what_it_is_and_is_not_saved() = runBlocking {
        answer = { page ->
            val entries = (1..3).joinToString(",") { """{"_type":"url","ie_key":"Youtube","url":"https://www.youtube.com/watch?v=v$it","title":"Part $it"}""" }
            PageReading.read("""{"_type":"playlist","title":"Open talks","extractor_key":"YoutubeTab","playlist_count":3,"entries":[$entries]}""", page.url)!!
        }
        val p = pages()
        val l = p.look(list)
        assertEquals(Look.State.LIST, l.state)
        assertEquals("Open talks", l.name)
        assertEquals(3, l.count)
        assertTrue("not hundreds of downloads by surprise", p.save(list, 1, null, Duplicates.RENAME).isEmpty())
        assertTrue(added.isEmpty())
    }

    @Test
    fun a_page_the_network_kept_from_being_looked_at_is_looked_at_again() = runBlocking {
        val p = pages()
        var tries = 0
        answer = { if (tries++ == 0) throw LookFailed(Why.NETWORK) else video(it) }
        val failed = p.look(talk)
        assertEquals(Look.State.BAD, failed.state)
        assertEquals(Problem.NETWORK, failed.problem)
        assertTrue("its row offers to look again", failed.again)
        assertEquals("not kept: asked again", Look.State.LOOKING, p.first(talk).state)
        val l = p.look(talk)
        assertEquals(Look.State.VIDEO, l.state)
        assertEquals("A Talk", l.name)
        assertFalse(l.again)
        assertEquals(listOf(talk, talk), asked.toList())
    }

    @Test
    fun a_page_only_for_people_signed_in_is_asked_once() = runBlocking {
        val p = pages()
        answer = { throw LookFailed(Why.SIGN_IN) }
        val l = p.look(talk)
        assertEquals(Look.State.BAD, l.state)
        assertEquals(Problem.SIGN_IN, l.problem)
        assertFalse("no second try offered", l.again)
        assertEquals(Look.State.BAD, p.look(talk).state)
        assertEquals(Look.State.BAD, p.first(talk).state)
        assertEquals(1, asked.size)
    }

    @Test
    fun two_pages_at_a_time_and_each_once() = runBlocking {
        val gate = CompletableDeferred<Unit>()
        val inside = AtomicInteger()
        val most = AtomicInteger()
        answer = { page ->
            most.accumulateAndGet(inside.incrementAndGet()) { a, b -> maxOf(a, b) }
            try {
                gate.await()
                video(page)
            } finally {
                inside.decrementAndGet()
            }
        }
        val p = pages()
        val urls = (1..5).map { "https://www.youtube.com/watch?v=v$it" }
        val all = (urls + urls[0]).map { u -> async(Dispatchers.Default) { p.look(u) } }
        withTimeout(5_000) { while (asked.size < 2) delay(10) }
        delay(300)
        assertEquals("the others wait their turn", 2, asked.size)
        gate.complete(Unit)
        assertTrue(all.awaitAll().all { it.state == Look.State.VIDEO })
        assertEquals(2, most.get())
        assertEquals("the same page asked for twice is looked at once", 5, asked.size)
    }

    @Test
    fun other_addresses_and_a_phone_that_cant_look_stay_as_they_were() {
        val p = pages()
        assertFalse("a file", p.takes("https://example.org/films/a.mp4"))
        assertFalse("a page of no known kind", p.takes("https://example.com/article"))
        assertFalse(p.takes("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10"))
        assertFalse("Android 6: the server is asked, as before", pages(sdk = 23).takes(talk))
    }
}
