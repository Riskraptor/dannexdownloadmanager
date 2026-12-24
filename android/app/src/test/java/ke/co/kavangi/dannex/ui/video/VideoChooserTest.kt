package ke.co.kavangi.dannex.ui.video

import ke.co.kavangi.dannex.core.Updates
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.naming.VideoPages
import ke.co.kavangi.dannex.video.LastChoice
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
import ke.co.kavangi.dannex.video.Wanted
import ke.co.kavangi.dannex.video.Why
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.Locale

/** What the sheet does with a page, whatever it looks like: choices, parts, lists, names taken, going back. */
class VideoChooserTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val now = CoroutineScope(Dispatchers.Unconfined)
    private val added = mutableListOf<NewVideo>()
    private val asked = mutableListOf<Pair<PageRef, Int>>()
    private var answer: suspend (PageRef, Int) -> PageAnswer = { p, _ -> video(p) }
    private var adds: (NewVideo) -> Added = { Added.New(1) }

    private fun video(p: PageRef): PageAnswer = PageReading.read(javaClass.getResource("/video/youtube.json")!!.readText(), p.url)!!

    private fun desk(sdk: Int = 34): VideoDesk {
        val none = tmp.newFolder()
        File(none, Tools.ENGINE).writeText("x")
        File(none, Tools.ENGINE_FILES).writeText("x")
        val looker = object : Looker {
            override suspend fun look(page: PageRef, media: PageMedia?, from: Int, to: Int): PageAnswer {
                asked += page to from
                return answer(page, from)
            }
        }
        val tools = Tools(ToolHome(none, File(none, "t"), File(none, "c"), "1", "2026.12.12", sdk, true)) { _, _, _, _, _ -> Ran(0, ByteArray(0), "") }
        return VideoDesk(looker, tools, Remembered(File(none, "last")), { VideoQuality.ASK }, { _, _, _, _ -> true }, { Locale.ENGLISH }, { v ->
            added += v
            adds(v)
        })
    }

    private fun chooser(page: PageRef = PageRef("https://www.youtube.com/watch?v=a"), sdk: Int = 34, there: List<String> = emptyList()) =
        VideoChooser(desk(sdk), now, now, page, there = { there })

    private val VideoChooser.pick get() = (show as Show.One).pick
    private val VideoChooser.list get() = (show as Show.Many).pick

    @Test
    fun one_tap_saves_the_usual() {
        val c = chooser()
        c.start()
        assertEquals(1080, c.pick.choice?.lines)
        c.save(c.pick)
        assertEquals(Show.Saved(1, 0), c.show)
        assertEquals("A Talk.mp4", added.single().name)
    }

    @Test
    fun a_part_stays_inside_the_video() {
        val c = chooser()
        c.start()
        val p = c.pick
        assertEquals(212_000, p.length)
        p.part(60_000, 30_000)
        assertEquals(30_000L to 60_000L, p.from to p.to)
        assertTrue(p.part)
        assertEquals(60_000L, p.wanted(false)?.to)
        // About a seventh of it is fetched.
        assertTrue(p.size < p.choice!!.size / 5)
        p.part(10_000, 900_000)
        assertEquals(10_000L to 0L, p.from to p.to)
        p.part(5_000, 5_200)
        assertFalse(p.part)
        p.part(0, 212_000)
        assertFalse(p.part)
    }

    @Test
    fun a_name_taken_is_asked_about_once() {
        val c = chooser()
        c.start()
        adds = { Added.NameTaken("A Talk.mp4", "Download") }
        c.save(c.pick)
        assertEquals(Show.Taken("A Talk.mp4", "Download"), c.show)
        adds = { Added.New(2) }
        c.answer(Duplicates.RENAME)
        assertEquals(Show.Saved(1, 0), c.show)
        assertEquals(Duplicates.RENAME, added.last().duplicates)
        // Not now: the choices are there again.
        val d = chooser()
        d.start()
        adds = { Added.NameTaken("A Talk.mp4", "Download") }
        d.save(d.pick)
        d.answer(Duplicates.SKIP)
        assertTrue(d.show is Show.One)
    }

    @Test
    fun the_sign_in_goes_along_only_when_said_so() {
        answer = { p, _ -> if (p.cookies == null) throw LookFailed(Why.SIGN_IN) else video(p) }
        val c = chooser(PageRef("https://www.youtube.com/watch?v=a", cookies = "SID=1"))
        c.start()
        assertEquals(Why.SIGN_IN, (c.show as Show.Failed).why)
        assertTrue(c.canSignIn)
        assertNull(asked.single().first.cookies)
        c.withSignIn()
        assertTrue(c.show is Show.One)
        c.save(c.pick)
        assertEquals("SID=1", added.single().page.cookies)
        assertTrue(added.single().wanted.signedIn)
    }

    private fun entries(from: Int, n: Int, kind: String = "Youtube") =
        (from until from + n).joinToString(",") { """{"_type":"url","ie_key":"$kind","url":"https://www.youtube.com/watch?v=v$it","title":"Part $it"}""" }

    private fun listOf100(from: Int, total: Int) =
        PageReading.read("""{"_type":"playlist","title":"All","extractor_key":"YoutubeTab","playlist_count":$total,"entries":[${entries(from, minOf(100, total - from + 1))}]}""", "https://www.youtube.com/playlist?list=PL1")!!

    @Test
    fun a_list_to_its_end_without_what_is_there() {
        answer = { _, from -> listOf100(from, 230) }
        val c = chooser(PageRef("https://www.youtube.com/playlist?list=PL1"), there = listOf("https://youtu.be/v2#ddm-v1080mp4"))
        c.start()
        val l = c.list
        assertEquals(100, l.entries.size)
        assertTrue(l.more)
        assertTrue(l.has(l.entries[1]))
        l.tickAll()
        assertEquals(99, l.chosen.size)
        assertTrue(l.allTicked)
        c.more(l, whole = true)
        assertEquals(230, l.entries.size)
        assertFalse(l.more)
        assertEquals(229, l.chosen.size)
        l.query = "part 22"
        assertEquals(listOf(22) + (220..229), l.shown.map { it.title.removePrefix("Part ").toInt() })
        l.tickAll()
        assertEquals(218, l.chosen.size)
        l.quality = LastChoice(Wanted.VIDEO, 480)
        l.numbered = true
        c.save(l)
        assertEquals(Show.Saved(218, 0), c.show)
        assertEquals("01 Part 1.mp4", added.first().name)
        assertEquals(480, added.first().wanted.lines)
    }

    @Test
    fun the_queue_chosen_on_the_sheet_goes_along() {
        val c = VideoChooser(desk(), now, now, PageRef("https://www.youtube.com/watch?v=a"), queue = 2)
        c.start()
        c.save(c.pick)
        assertEquals("as it was opened", 2L, added.last().queueId)
        val d = VideoChooser(desk(), now, now, PageRef("https://www.youtube.com/watch?v=a"), queue = 2)
        d.start()
        d.queue = 3
        d.save(d.pick)
        assertEquals("another chosen on it", 3L, added.last().queueId)
        // A list's ticked videos, each.
        answer = { _, from -> listOf100(from, 3) }
        val l = VideoChooser(desk(), now, now, PageRef("https://www.youtube.com/playlist?list=PL1"), queue = 5)
        l.start()
        l.list.tickAll()
        l.save(l.list)
        assertEquals(listOf(5L, 5L, 5L), added.takeLast(3).map { it.queueId })
    }

    @Test
    fun into_a_list_and_back() {
        answer = { p, from -> if ("playlist?list=" in p.url) listOf100(from, 3) else video(p) }
        val c = chooser(PageRef("https://www.youtube.com/watch?v=a&list=PL1"))
        c.start()
        // Its address names a playlist too: the video is what was asked for, the list one tap away.
        assertTrue(c.show is Show.One)
        assertEquals("https://www.youtube.com/playlist?list=PL1", c.around)
        c.open("https://www.youtube.com/playlist?list=PL1")
        assertTrue(c.show is Show.Many)
        assertNull(c.around)
        assertTrue(c.canGoBack)
        c.goBack()
        assertFalse(c.canGoBack)
        assertEquals("https://www.youtube.com/watch?v=a&list=PL1", c.page.url)
    }

    @Test
    fun a_look_cut_short_begins_again_when_gone_back_to() {
        val never = CompletableDeferred<PageAnswer>()
        answer = { _, _ -> never.await() }
        val c = chooser()
        c.start()
        assertEquals(Show.Looking, c.show)
        answer = { p, _ -> video(p) }
        c.open("https://vimeo.com/1")
        c.goBack()
        assertTrue(c.show is Show.One)
    }

    @Test
    fun an_android_too_old_says_so_without_a_look() {
        val c = chooser(sdk = 23)
        c.start()
        assertEquals(Show.Unable(Tools.Able.OLD_ANDROID), c.show)
        assertTrue(asked.isEmpty())
    }

    @Test
    fun times_typed_with_digits_alone() {
        assertEquals("1:30", PartTimes.shown("130"))
        assertEquals("0:05", PartTimes.shown("5"))
        assertEquals("1:02:03", PartTimes.shown("10203"))
        assertEquals("12:34:56", PartTimes.shown("99123456"))
        assertEquals(90_000L, PartTimes.ms("1:30"))
        assertEquals(3_723_000L, PartTimes.ms("10203"))
        // Seconds over sixty count on, as a timer has them; digits of any script.
        assertEquals(90_000L, PartTimes.ms("90"))
        assertEquals(90_000L, PartTimes.ms("١٣٠"))
        assertNull(PartTimes.ms(""))
    }

    @Test
    fun pages_of_many_videos() {
        assertTrue(VideoPages.isListPage("https://www.youtube.com/@someone"))
        assertTrue(VideoPages.isListPage("https://www.youtube.com/channel/UC1/videos"))
        assertTrue(VideoPages.isListPage("https://vimeo.com/showcase/123"))
        assertFalse(VideoPages.isListPage("https://www.youtube.com/watch?v=a"))
        assertFalse(VideoPages.isListPage("https://vimeo.com/123"))
        assertFalse(VideoPages.isListPage("https://example.com/@someone"))
    }

    @Test
    fun the_apps_own_update_is_the_processors() {
        assertEquals(listOf("dannex-android-arm64-v8a.apk", "dannex-android.apk"), Updates.names(listOf("arm64-v8a", "armeabi-v7a")))
        assertEquals(listOf("dannex-android.apk"), Updates.names(emptyList()))
        assertEquals(listOf("dannex-android.apk"), Updates.names(listOf("../x")))
    }
}
