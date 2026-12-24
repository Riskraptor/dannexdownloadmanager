package ke.co.kavangi.dannex.ui.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.res.stringResource
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.phone.DownloadRow
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.QueueRow
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.video.Away
import ke.co.kavangi.dannex.ui.video.LocalPictures
import ke.co.kavangi.dannex.ui.video.Show
import ke.co.kavangi.dannex.ui.video.VideoBody
import ke.co.kavangi.dannex.ui.video.VideoChooser
import ke.co.kavangi.dannex.video.LookFailed
import ke.co.kavangi.dannex.video.Looker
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
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.util.Locale
import kotlin.math.sin

/**
 * The video sheet in each of its states, and the rows of videos on their way, with the open
 * movies' names and pictures drawn here.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class VideoShotsTest {
    @get:Rule(order = 0)
    val tmp = TemporaryFolder()

    @get:Rule(order = 1)
    val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    private val now = CoroutineScope(Dispatchers.Unconfined)

    private fun chooser(page: String, cookies: String? = null, sdk: Int = 34, there: List<String> = emptyList(), answer: suspend (PageRef) -> PageAnswer): VideoChooser {
        val dir = tmp.newFolder()
        File(dir, Tools.ENGINE).writeText("x")
        File(dir, Tools.ENGINE_FILES).writeText("x")
        val looker = object : Looker {
            override suspend fun look(page: PageRef, media: PageMedia?, from: Int, to: Int) = if (from > 1) CompletableDeferred<PageAnswer>().await() else answer(page)
        }
        val tools = Tools(ToolHome(dir, File(dir, "t"), File(dir, "c"), "1", "2026.12.12", sdk, true)) { _, _, _, _, _ -> Ran(0, ByteArray(0), "") }
        val desk = VideoDesk(looker, tools, Remembered(File(dir, "last")), { VideoQuality.ASK }, { _, _, _, _ -> true }, { Locale.ENGLISH }, { Added.New(1) })
        return VideoChooser(desk, now, now, PageRef(page, cookies = cookies), there = { there }).also { it.start() }
    }

    private fun read(json: String, page: String) = PageReading.read(json, page)!!

    // ---- pictures drawn here --------------------------------------------------------------------

    /** Hills under an evening sky, another for every [seed]. */
    private fun hills(seed: Int): ImageBitmap {
        val b = Bitmap.createBitmap(480, 270, Bitmap.Config.ARGB_8888)
        val c = Canvas(b)
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        val hue = floatArrayOf(28f, 205f, 340f, 160f, 260f, 48f, 190f, 12f)[Math.floorMod(seed, 8)]
        fun shade(h: Float, s: Float, v: Float) = android.graphics.Color.HSVToColor(floatArrayOf((h + 360) % 360, s, v))
        p.shader = LinearGradient(0f, 0f, 0f, 270f, shade(hue + 190, 0.55f, 0.45f), shade(hue, 0.5f, 0.98f), Shader.TileMode.CLAMP)
        c.drawRect(0f, 0f, 480f, 270f, p)
        p.shader = null
        p.color = shade(hue, 0.15f, 1f)
        c.drawCircle(90f + Math.floorMod(seed * 71, 300), 110f, 26f, p)
        for (layer in 0..2) {
            p.color = shade(hue + 200, 0.5f, 0.42f - layer * 0.12f)
            val path = Path().apply {
                moveTo(0f, 270f)
                for (x in 0..480 step 8) lineTo(x.toFloat(), 150f + layer * 38 + 26 * sin(x / (70.0 - layer * 14) + seed + layer * 2).toFloat())
                lineTo(480f, 270f)
                close()
            }
            c.drawPath(path, p)
        }
        return b.asImageBitmap()
    }

    private val pictures: suspend (String, Int) -> ImageBitmap? = { url, _ -> hills(url.filter { it.isDigit() }.toIntOrNull() ?: 0) }

    // ---- the sheet ------------------------------------------------------------------------------

    @Composable
    private fun Frame(content: @Composable ColumnScope.() -> Unit) {
        Box(Modifier.fillMaxSize().background(Color(0x66000000)).padding(top = 52.dp), contentAlignment = Alignment.BottomCenter) {
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(topStart = 30.dp, topEnd = 30.dp)).background(Ddm.colors.raised).padding(bottom = 22.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(Modifier.padding(vertical = 20.dp).size(32.dp, 4.dp).clip(CircleShape).background(Ddm.colors.textSecondary.copy(alpha = 0.4f)))
                content()
            }
        }
    }

    private fun shoot(
        name: String, chooser: VideoChooser, unpacking: Float? = null, computers: Boolean = true, looks: List<Look> = Look.ALL,
        capture: ComposeContentTestRule.() -> SemanticsNodeInteraction = { onRoot() },
    ) {
        val away = Away(chooser, null, now)
        rule.shoot("video", name, looks, capture = capture) {
            Frame {
                CompositionLocalProvider(LocalPictures provides pictures) {
                    VideoBody(
                        chooser, unpacking, if (computers) FakeData.computers.take(1) else emptyList(), away,
                        queueRow = { QueueRow(listOf(QueueEntity(id = QueueEntity.MAIN, name = "")), QueueEntity.MAIN, { Standing.Open() }) {} },
                    ) { it() }
                }
            }
        }
    }

    private fun format(id: String, ext: String, size: Long, height: Int = 0, v: String = "none", a: String = "none", fps: Int = 24, hdr: Boolean = false, more: String = "") =
        """{"format_id":"$id","url":"https://media.example.org/$id","ext":"$ext","protocol":"https","height":${if (height > 0) height else "null"},"width":${if (height > 0) height * 16 / 9 else "null"},"fps":$fps,"vcodec":"$v","acodec":"$a","filesize":$size,"tbr":${if (height > 0) height * 3 else 130},"dynamic_range":${if (hdr) "\"HDR10\"" else "\"SDR\""}$more}"""

    private fun movie(subtitles: Boolean = true) = """{"title":"Sintel, the third open movie by the Blender Foundation","webpage_url":"https://video.example.org/w/1","extractor_key":"Generic","channel":"Blender Foundation",
        "duration":888,"thumbnail":"https://i.example.org/1.jpg","formats":[
        ${format("v4h", "webm", 1_420_000_000, 2160, "vp09.02.51.10", fps = 60, hdr = true)},${format("v4", "webm", 1_180_000_000, 2160, "vp9", fps = 60)},
        ${format("v10", "mp4", 214_000_000, 1080, "avc1.640028")},${format("v7", "mp4", 118_000_000, 720, "avc1.4d401f")},${format("v4s", "mp4", 61_000_000, 480, "avc1.4d401e")},
        ${format("w3", "mp4", 48_000_000, 360, "avc1.42001e", "mp4a.40.2")},${format("a1", "m4a", 14_300_000, a = "mp4a.40.2")},${format("a2", "webm", 13_100_000, a = "opus")}],
        "chapters":[{"title":"The snow","start_time":0,"end_time":92},{"title":"A market by the sea","start_time":92,"end_time":301},{"title":"Dragons","start_time":301,"end_time":642},{"title":"The cave","start_time":642,"end_time":888}]
        ${if (subtitles) ""","subtitles":{"en":[{"ext":"vtt","url":"https://media.example.org/en.vtt","name":"English"}],"de":[{"ext":"vtt","url":"https://media.example.org/de.vtt","name":"Deutsch"}],"sw":[{"ext":"vtt","url":"https://media.example.org/sw.vtt","name":"Kiswahili"}]}""" else ""}}"""

    private val page = "https://video.example.org/w/1"

    @Test fun looking() = shoot("looking", chooser(page) { CompletableDeferred<PageAnswer>().await() })

    @Test fun first_time() = shoot("first-time", chooser(page) { CompletableDeferred<PageAnswer>().await() }, unpacking = 0.46f)

    @Test fun video() = shoot("video", chooser(page) { read(movie(), page) })

    /** Further down: the sound alone, and what can be chosen besides, opened. */
    @Test fun choices() = shoot("choices", chooser(page) { read(movie(), page) }.also { c -> (c.show as Show.One).pick.run { subtitles = listOf("en"); part(92_000, 301_000) } }) {
        toTheEnd()
        onNodeWithTag("fold-subtitles").performClick()
        mainClock.advanceTimeBy(900)
        toTheEnd()
        onNodeWithTag("fold-part").performClick()
        mainClock.advanceTimeBy(900)
        toTheEnd()
        onRoot()
    }

    /**
     * The sheet scrolled to its end. Not performScrollTo: it scrolls with an animation and waits
     * for it, and this clock moves only when told to, so it would wait for ever.
     */
    private fun ComposeContentTestRule.toTheEnd() {
        onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.VerticalScrollAxisRange) and hasScrollAction()).onFirst()
            .performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, 20_000f) }
        mainClock.advanceTimeBy(2_000)
        waitForIdle()
    }

    @Test fun live() = shoot(
        "live",
        chooser("https://video.example.org/live/3") {
            read(
                """{"title":"Jazz from the harbour, live","webpage_url":"https://video.example.org/live/3","extractor_key":"Generic","channel":"Harbour Radio","is_live":true,"thumbnail":"https://i.example.org/3.jpg","formats":[
                {"format_id":"h1","url":"https://media.example.org/h1.m3u8","ext":"mp4","protocol":"m3u8_native","height":1080,"width":1920,"fps":50,"vcodec":"avc1.64002a","acodec":"mp4a.40.2","tbr":6000},
                {"format_id":"h2","url":"https://media.example.org/h2.m3u8","ext":"mp4","protocol":"m3u8_native","height":720,"width":1280,"fps":25,"vcodec":"avc1.4d401f","acodec":"mp4a.40.2","tbr":3000}]}""",
                it.url,
            )
        },
        looks = listOf(Look.DARK, Look.LIGHT),
    )

    private val titles = listOf(
        "Big Buck Bunny", "Elephants Dream", "Sintel", "Tears of Steel", "Cosmos Laundromat, first cycle", "Caminandes: Llama Drama", "Caminandes: Gran Dillama",
        "Agent 327: Operation Barbershop", "Spring", "Coffee Run", "Sprite Fright", "Charge", "Wing It!",
    )

    private val list = "https://video.example.org/playlist/7"

    private fun movies(it: PageRef) = read(
        """{"_type":"playlist","title":"Open movies, all of them","extractor_key":"Generic","webpage_url":"$list","channel":"Blender Foundation","playlist_count":13,"entries":[${
            titles.mapIndexed { i, t -> """{"_type":"url","url":"https://video.example.org/w/${i + 1}","title":"${if (i == 4) "[Private video]" else t}","duration":${190 + i * 97},"thumbnails":[{"url":"https://i.example.org/${i + 1}.jpg","width":480,"height":270}]}""" }.joinToString(",")
        }]}""",
        it.url,
    )

    @Test fun list() = shoot(
        "list",
        chooser(list, there = listOf("https://video.example.org/w/2")) { movies(it) }.also { c ->
            val l = (c.show as Show.Many).pick
            listOf(0, 2, 3).forEach { l.tick(l.entries[it]) }
        },
    )

    @Test fun post() = shoot(
        "post",
        chooser("https://social.example.org/p/5") { p ->
            fun one(n: Int, s: Int) = """{"id":"$n","title":"Clip $n","webpage_url":"${p.url}","duration":$s,"thumbnail":"https://i.example.org/${n + 4}.jpg","formats":[${format("p$n", "mp4", s * 310_000L, 720, "avc1.4d401f", "mp4a.40.2", 30)}]}"""
            read("""{"_type":"playlist","title":"Weekend in the hills","extractor_key":"Generic","webpage_url":"${p.url}","entries":[${one(1, 14)},${one(2, 38)},${one(3, 9)}]}""", p.url)
        },
        looks = listOf(Look.DARK, Look.LIGHT),
    )

    @Test fun sign_in() = shoot("sign-in", chooser("https://video.example.org/w/9", cookies = "a=b") { throw LookFailed(Why.SIGN_IN) })

    @Test fun site_changed() = shoot("cant-read", chooser("https://video.example.org/w/9") { throw LookFailed(Why.OTHER, "The page could not be read") })

    @Test fun protected_video() = shoot("protected", chooser("https://video.example.org/w/9") { throw LookFailed(Why.PROTECTED) }, looks = listOf(Look.DARK, Look.LIGHT))

    @Test fun old_android() = shoot("old-android", chooser("https://video.example.org/w/9", sdk = 23) { error("not looked at") }, looks = listOf(Look.DARK, Look.LONG))

    @Test fun saved() = shoot("saved", chooser(page) { read(movie(), page) }.also { c -> c.save((c.show as Show.One).pick) }, looks = listOf(Look.DARK, Look.LIGHT))

    // ---- their rows -----------------------------------------------------------------------------

    @Test fun rows() = rule.shoot("video", "rows") {
        val fmt = rememberFormats()
        val mb = 1L shl 20
        fun e(id: Long, name: String, done: Long, size: Long, speed: Long, step: Live.Step? = null, recorded: Long = 0) = Entry.Download(
            DownloadEntity(id = id, url = "https://video.example.org/w/$id", fileName = name, dir = "/storage/emulated/0/Download", size = size, done = done, state = DownloadState.RUNNING, addedAt = FakeData.now, media = "{}"),
            Live(done, size, speed, 4, step = step, recorded = recorded),
        )
        val rows = listOf(
            e(1, "Spring.mp4", 0, -1, 0, Live.Step.LOOKING),
            e(2, "Sintel, the third open movie.mp4", 121 * mb, 218 * mb, 5 * mb),
            e(3, "Jazz from the harbour, live.mp4", 486 * mb, -1, mb, Live.Step.RECORDING, 1_394_000),
            e(4, "Tears of Steel.mp4", 390 * mb, 390 * mb, 0, Live.Step.JOINING),
        )
        LargeTitleScreen(title = stringResource(R.string.tab_phone), subtitle = "4 items") {
            items(rows.size) { i ->
                CardSegment(i, rows.size) {
                    Box(Modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp)) { DownloadRow(rows[i], fmt, { "" }, false, null) {} }
                }
            }
            item { Spacer(Modifier.height(8.dp)) }
        }
    }
}
