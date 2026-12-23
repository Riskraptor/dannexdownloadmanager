package ke.co.kavangi.dannex.downloads

import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.util.concurrent.ConcurrentLinkedQueue

/** "Add several" looks at each address once: its name and size, or why it is none. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class LookingTest {
    private val server = MockWebServer()
    private val asked = ConcurrentLinkedQueue<RecordedRequest>()
    private val looks = Looks(OkHttpClient(), "test")

    @Before
    fun up() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                asked += request
                val b = MockResponse.Builder()
                return when (request.url.encodedPath) {
                    "/film.mp4" -> b.code(206).addHeader("Content-Type", "video/mp4").addHeader("Content-Range", "bytes 0-0/7340032").body("x")
                    "/get" -> b.code(206).addHeader("Content-Type", "application/zip").addHeader("Content-Disposition", "attachment; filename=\"photos.zip\"")
                        .addHeader("Content-Range", "bytes 0-0/99").body("x")
                    "/whole.bin" -> b.code(200).body("twelve bytes")
                    "/empty.txt" -> b.code(416).addHeader("Content-Range", "bytes */0")
                    "/article" -> b.code(200).addHeader("Content-Type", "text/html; charset=utf-8").body("<html>")
                    "/secret.pdf" -> b.code(403)
                    else -> b.code(404)
                }.build()
            }
        }
        server.start()
    }

    @After
    fun down() = server.close()

    private fun url(path: String) = server.url(path).toString()

    @Test
    fun a_file_says_its_name_and_size() = runBlocking {
        assertEquals(Look(Look.State.READY, "film.mp4", 7_340_032), looks.look(url("/film.mp4")))
        assertEquals("the server's own name", Look(Look.State.READY, "photos.zip", 99), looks.look(url("/get")))
        assertEquals("a server without ranges", Look(Look.State.READY, "whole.bin", 12), looks.look(url("/whole.bin")))
        assertEquals("bytes=0-0", asked.first().headers["Range"])
        assertTrue(looks.look(url("/empty.txt")).usable)
    }

    @Test
    fun a_page_a_lost_file_and_a_refusal_are_told_apart() = runBlocking {
        assertEquals(Look.State.PAGE, looks.look(url("/article")).state)
        assertEquals(Problem.GONE, looks.look(url("/nothing.zip")).problem)
        val refused = looks.look(url("/secret.pdf"))
        assertEquals(Problem.DENIED, refused.problem)
        assertFalse(refused.usable)
    }

    @Test
    fun a_magnet_and_an_address_of_another_kind_ask_nobody() = runBlocking {
        val magnet = looks.look("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel")
        assertEquals(Look(Look.State.MAGNET, "Sintel"), magnet)
        assertEquals(Look.State.BAD, looks.look("ftp://example.org/a.iso").state)
        assertEquals(0, asked.size)
    }

    @Test
    fun the_same_address_is_asked_once_however_often_the_list_changes() = runBlocking {
        val u = url("/film.mp4")
        assertEquals(Look.State.LOOKING, looks.first(u).state)
        List(5) { async { looks.look(u) } }.awaitAll()
        looks.look(u)
        assertEquals(1, asked.size)
        assertEquals(7_340_032, looks.first(u).size)
    }

    @Test
    fun a_server_that_doesnt_answer_may_answer_later() = runBlocking {
        val u = url("/film.mp4")
        server.close()
        val l = looks.look(u)
        assertTrue("worth adding: the download tries again as any", l.usable)
        assertEquals(Problem.NETWORK, l.problem)
    }
}
