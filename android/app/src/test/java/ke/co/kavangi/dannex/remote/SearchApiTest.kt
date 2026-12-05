package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonElement
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.util.concurrent.TimeUnit

/**
 * Torrent search's requests against a fake DDM: the search's number in its address, the
 * computer's `superseded`, a request that runs out at its deadline and one dropped the moment
 * its coroutine is cancelled (the next search never waits behind it).
 */
class SearchApiTest {
    private lateinit var ddm: FakeDdm
    private val client = RemoteClient()

    @Before
    fun up() {
        ddm = FakeDdm().start()
    }

    @After
    fun down() = ddm.close()

    private fun target() = runBlocking { (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value }
        .let { Target(ddm.host, ddm.port, it.der, it.sha256, ddm.token) }

    private val page = """{"results":[{"hash":"08ada5a7a6183aae1e09d831df6748d566095a10","name":"Sintel","size":1,"files":1,"kind":"video","seeds":4,"peers":1,"added":0,"checked":null,"magnet":"magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10"}],"total":1,"page":1,"pages":1,"indexed":9,"crawling":true}"""

    private fun json(code: Int, body: String) = MockResponse.Builder().code(code).addHeader("Content-Type", "application/json").body(body)

    @Test
    fun the_search_carries_its_number_and_superseded_is_told_apart() = runBlocking {
        val t = target()
        ddm.route = { r -> if (r.url.encodedPath == "/api/search") json(200, page).build() else null }
        val ok = client.search(t, SearchQuery("sintel", page = 2, n = 1_234)) as RemoteResult.Ok
        assertEquals("Sintel", ok.value.hits.single().name)
        val url = ddm.requests.last().url
        assertEquals("1234", url.queryParameter("n"))
        assertEquals("2", url.queryParameter("page"))
        ddm.route = { json(503, """{"error":"superseded","code":"superseded"}""").build() }
        val e = client.search(t, SearchQuery("sintel", n = 1_233)) as RemoteResult.Err
        assertEquals(Search.SUPERSEDED, e.code)
    }

    @Test
    fun a_gzipped_page_is_asked_for_and_read() = runBlocking {
        val t = target()
        val packed = okio.Buffer().also { b -> okio.GzipSink(b).use { it.write(okio.Buffer().writeUtf8(page), page.length.toLong()) } }
        ddm.route = { json(200, "").body(packed).addHeader("Content-Encoding", "gzip").build() }
        val ok = client.search(t, SearchQuery("sintel")) as RemoteResult.Ok
        assertEquals("Sintel", ok.value.hits.single().name)
        assertEquals("gzip", ddm.requests.last().headers["Accept-Encoding"])
    }

    @Test
    fun a_question_runs_out_at_its_deadline() = runBlocking {
        val t = target()
        ddm.route = { json(200, page).headersDelay(20, TimeUnit.SECONDS).build() }
        val since = System.nanoTime()
        val r = client.call(t, "/api/search?q=x", null, JsonElement.serializer(), "GET", deadlineMs = 700)
        val took = (System.nanoTime() - since) / 1_000_000
        assertEquals(Failure.UNREACHABLE, (r as RemoteResult.Err).failure)
        assertTrue("took $took ms", took in 600..5_000)
    }

    @Test
    fun a_cancelled_search_is_dropped_at_once_and_the_next_one_answered() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.queryParameter("q") == "slow") json(200, page).headersDelay(20, TimeUnit.SECONDS).build() else json(200, page).build()
        }
        val slow = async(Dispatchers.IO) { client.search(t, SearchQuery("slow")) }
        delay(300)
        val since = System.nanoTime()
        slow.cancel()
        withTimeout(2_000) { slow.join() }
        assertTrue((System.nanoTime() - since) / 1_000_000 < 2_000)
        // The next one doesn't wait for the slow one's answer.
        val next = withTimeout(5_000) { client.search(t, SearchQuery("fast")) }
        assertTrue(next is RemoteResult.Ok)
    }
}
