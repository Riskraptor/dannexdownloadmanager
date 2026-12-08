package ke.co.kavangi.dannex.remote

import ke.co.kavangi.dannex.core.Updates
import ke.co.kavangi.dannex.ui.transfer.folderOf
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.ByteArrayInputStream

/** Search, sending files both ways and the events stream, against a fake DDM. */
class TransfersApiTest {
    private lateinit var ddm: FakeDdm
    private val client = RemoteClient()

    @Before
    fun up() {
        ddm = FakeDdm().start()
    }

    @After
    fun down() = ddm.close()

    private fun target(): Target {
        val a = runBlocking { (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value }
        return Target(ddm.host, ddm.port, a.der, a.sha256, ddm.token)
    }

    private fun json(code: Int, body: String) =
        MockResponse.Builder().code(code).addHeader("Content-Type", "application/json").body(body).build()

    @Test
    fun search_sends_the_query_and_reads_the_page() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/search") {
                json(
                    200,
                    """{"results":[{"hash":"08ADA5A7A6183AAE1E09D831DF6748D566095A10","name":"Sintel","size":129241752,"files":11,"kind":"video",
                       "seeds":40,"peers":3,"added":1764633600,"checked":null,
                       "magnet":"magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel"},
                      {"hash":"dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c","name":"Big Buck Bunny","size":276445467,"files":3,"kind":"video",
                       "seeds":null,"peers":null,"added":1764547200,"checked":null,"magnet":"magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"}],
                      "total":61,"page":1,"pages":2,"indexed":48210,"crawling":true}""",
                )
            } else {
                null
            }
        }
        val page = (client.search(t, SearchQuery("sintel", type = "video", min = 1000, sort = "-seeds", page = 1)) as RemoteResult.Ok).value
        assertEquals(2, page.hits.size)
        val h = page.hits[0]
        assertEquals("08ada5a7a6183aae1e09d831df6748d566095a10", h.hash)
        assertEquals(40, h.seeds)
        assertEquals(11, h.files)
        assertEquals("video", h.kind)
        assertEquals(1764633600L, h.added)
        assertNull(page.hits[1].seeds)
        assertEquals(2, page.pages)
        assertEquals(61L, page.total)
        assertEquals(48210L, page.indexed)
        assertTrue(page.crawling)
        val req = ddm.requests.last { it.url.encodedPath == "/api/search" }
        assertEquals("sintel", req.url.queryParameter("q"))
        assertEquals("video", req.url.queryParameter("type"))
        assertEquals("1000", req.url.queryParameter("min"))
        assertNull(req.url.queryParameter("max"))
        assertEquals("-seeds", req.url.queryParameter("sort"))
        assertEquals("1", req.url.queryParameter("page"))
    }

    @Test
    fun search_turned_off_on_the_computer_says_so() = runBlocking {
        val t = target()
        ddm.route = { r -> if (r.url.encodedPath.startsWith("/api/search")) json(409, """{"why":"search-off"}""") else null }
        val r = client.search(t, SearchQuery("x"))
        assertEquals(Failure.SEARCH_OFF, (r as RemoteResult.Err).failure)
    }

    @Test
    fun the_computer_is_asked_to_turn_search_on_and_says_how_it_grows() = runBlocking {
        val t = target()
        ddm.route = { r ->
            when (r.url.encodedPath) {
                "/api/search/ask-on" -> json(200, """{"started":"asked"}""")
                "/api/search" -> json(
                    200,
                    """{"results":[],"total":0,"page":1,"pages":0,"indexed":0,"crawling":false,"state":"waiting-downloads","per_hour":640}""",
                )
                else -> null
            }
        }
        assertEquals("asked", (client.searchAskOn(t) as RemoteResult.Ok).value)
        assertEquals("POST", ddm.requests.last { it.url.encodedPath == "/api/search/ask-on" }.method)
        val page = (client.search(t, SearchQuery("ubuntu")) as RemoteResult.Ok).value
        assertEquals("waiting-downloads", page.state)
        assertEquals(640, page.perHour)
        // An older DDM says neither: empty and 0, never a failure.
        assertEquals("", SearchParse.page(RemoteJson.parseToJsonElement("""{"results":[],"indexed":3}""")).state)
    }

    @Test
    fun base32_magnets_are_looked_up_by_their_hash() {
        val hex = "08ada5a7a6183aae1e09d831df6748d566095a10"
        assertEquals(hex, Search.hashOf("magnet:?xt=urn:btih:BCW2LJ5GDA5K4HQJ3AY56Z2I2VTASWQQ&dn=Sintel"))
        assertEquals(hex, Search.hashOf("BCW2LJ5GDA5K4HQJ3AY56Z2I2VTASWQQ"))
        assertEquals(hex, Search.hashOf(hex.uppercase()))
        assertNull(Search.hashOf("sintel 2010"))
    }

    @Test
    fun an_older_ddm_without_search_is_not_supported() = runBlocking {
        val t = target()
        val r = client.search(t, SearchQuery("x"))
        assertEquals(Failure.NOT_SUPPORTED, (r as RemoteResult.Err).failure)
    }

    @Test
    fun a_results_files_and_trackers() = runBlocking {
        val t = target()
        val hash = "08ada5a7a6183aae1e09d831df6748d566095a10"
        ddm.route = { r ->
            when (r.url.encodedPath) {
                "/api/search/$hash" -> json(
                    200,
                    """{"torrent":{"hash":"$hash","name":"Sintel","size":129241752,"files":2,"kind":"video","seeds":4,"peers":1,
                       "added":1764633600,"checked":1764640000,"magnet":"magnet:?xt=urn:btih:$hash&dn=Sintel"},
                       "files":[{"path":"Sintel/Sintel.mp4","size":129000000},{"path":"Sintel/Sintel.en.srt","size":1652}],
                       "trackers":[],"verified":true}""",
                )
                "/api/search/0000000000000000000000000000000000000000" -> json(404, """{"code":"not-found"}""")
                else -> null
            }
        }
        val d = (client.searchDetail(t, hash) as RemoteResult.Ok).value
        assertEquals(listOf("Sintel/Sintel.mp4" to 129000000L, "Sintel/Sintel.en.srt" to 1652L), d.files)
        assertTrue(d.trackers.isEmpty())
        assertTrue(d.verified)
        assertEquals(1764640000L, d.hit.checked)
        val none = client.searchDetail(t, "0000000000000000000000000000000000000000") as RemoteResult.Err
        assertEquals("not-found", none.code)
    }

    @Test
    fun looking_now_starts_a_lookup_or_more_crawling() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/search/now") {
                if (r.body?.utf8()?.contains("magnet") == true) json(200, """{"started":"lookup","hash":"08ada5a7a6183aae1e09d831df6748d566095a10"}""")
                else json(200, """{"started":"look-more","minutes":10}""")
            } else {
                null
            }
        }
        val lookup = (client.searchNow(t, "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10") as RemoteResult.Ok).value
        assertTrue(lookup.lookup)
        assertEquals("08ada5a7a6183aae1e09d831df6748d566095a10", lookup.hash)
        val more = (client.searchNow(t, "open movie") as RemoteResult.Ok).value
        assertFalse(more.lookup)
        assertEquals(10, more.minutes)
        assertEquals("08ada5a7a6183aae1e09d831df6748d566095a10", Search.hashOf("magnet:?xt=urn:btih:08ADA5A7A6183AAE1E09D831DF6748D566095A10&dn=x"))
        assertEquals("08ada5a7a6183aae1e09d831df6748d566095a10", Search.hashOf(" 08ada5a7a6183aae1e09d831df6748d566095a10 "))
        assertNull(Search.hashOf("open movie"))
    }

    @Test
    fun a_file_goes_up_in_the_parts_the_computer_lacks_and_it_says_where_it_went() = runBlocking {
        val t = target()
        val size = 10
        val got = ByteArray(size)
        val have = sortedSetOf<Int>()
        val ranges = mutableListOf<String>()
        fun haveText(): String {
            // "a-b,c-d" from the bytes held.
            val out = mutableListOf<String>()
            var start = -1
            var prev = -2
            for (i in have) {
                if (i != prev + 1) {
                    if (start >= 0) out += "$start-$prev"
                    start = i
                }
                prev = i
            }
            if (start >= 0) out += "$start-$prev"
            return out.joinToString(",")
        }
        fun status() = """{"id":"u1","name":"a.bin","size":$size,"have":"${haveText()}","complete":${have.size == size}""" +
            (if (have.size == size) ""","saved_in":"Downloads"}""" else "}")
        // The computer already holds bytes 2..4 (a piece sent before a drop).
        for (i in 2..4) {
            have += i
            got[i] = i.toByte()
        }
        ddm.route = { r ->
            when {
                r.url.encodedPath == "/api/upload" && r.method == "POST" -> json(200, status())
                r.url.encodedPath == "/api/upload/u1" && r.method == "GET" -> json(200, status())
                r.url.encodedPath == "/api/upload/u1" && r.method == "PUT" -> {
                    val range = r.headers["Content-Range"].orEmpty()
                    ranges += range
                    val from = range.removePrefix("bytes ").substringBefore('-').toInt()
                    r.body?.toByteArray()?.forEachIndexed { i, b ->
                        got[from + i] = b
                        have += from + i
                    }
                    json(200, status())
                }
                else -> null
            }
        }
        val bytes = ByteArray(size) { it.toByte() }
        val st = (client.uploadStart(t, "a.bin", size.toLong(), "application/octet-stream") as RemoteResult.Ok).value
        assertEquals("u1", st.id)
        assertEquals(listOf(2L..4L), st.have)
        assertEquals(listOf(0L..1L, 5L..9L), st.missing())
        val start = ddm.requests.last { it.url.encodedPath == "/api/upload" }
        assertEquals("""{"name":"a.bin","size":10,"mime":"application/octet-stream"}""", start.body?.utf8())
        val input = ByteArrayInputStream(bytes)
        var reported = 0L
        var last: UploadStatus? = null
        var at = 0L
        for (gap in st.missing()) {
            input.skip(gap.first - at)
            val len = gap.last - gap.first + 1
            last = (client.uploadPiece(t, st.id, gap.first, len, size.toLong(), input) { reported += it } as RemoteResult.Ok).value
            at = gap.last + 1
        }
        assertEquals(listOf("bytes 0-1/10", "bytes 5-9/10"), ranges)
        assertArrayEquals(bytes, got)
        assertEquals(7L, reported)
        assertTrue(last!!.complete)
        assertEquals("Downloads", last.savedIn)
        assertTrue((client.uploadStatus(t, "u1") as RemoteResult.Ok).value.complete)
    }

    @Test
    fun a_full_disk_on_the_computer_says_how_much_is_needed() = runBlocking {
        val t = target()
        ddm.route = { r -> if (r.method == "POST") json(507, """{"why":"no-space","need":5000000000,"free":1000}""") else null }
        val r = client.uploadStart(t, "big.iso", 5_000_000_000, "application/octet-stream") as RemoteResult.Err
        assertEquals(Failure.NO_SPACE, r.failure)
        assertEquals("no-space:5000000000:1000", r.code)
        ddm.route = { q -> if (q.method == "POST") json(429, """{"why":"too-many-uploads"}""") else null }
        assertEquals(Failure.BUSY, (client.uploadStart(t, "a", 1, "x/y") as RemoteResult.Err).failure)
        ddm.route = { q -> if (q.method == "POST") json(413, """{"why":"too-large"}""") else null }
        assertEquals(Failure.TOO_LARGE, (client.uploadStart(t, "a", 1, "x/y") as RemoteResult.Err).failure)
    }

    @Test
    fun pairing_sends_this_phones_node_and_reads_the_computers() = runBlocking {
        val a = (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/pair") {
                json(200, """{"token":"t-9","id":"dev-9","name":"Phone","computer":"ddm-123","node":"${"b".repeat(64)}"}""")
            } else {
                null
            }
        }
        val ans = (client.pair(ddm.host, ddm.port, a, "12345678", "Phone", node = "a".repeat(64)) as RemoteResult.Ok).value
        assertEquals("ddm-123", ans.computer)
        assertEquals("b".repeat(64), ans.node)
        val req = ddm.requests.last { it.url.encodedPath == "/api/pair" }
        assertEquals("""{"code":"12345678","name":"Phone","node":"${"a".repeat(64)}"}""", req.body?.utf8())
        ddm.route = { r -> if (r.url.encodedPath == "/api/node") json(200, """{"node":"${"b".repeat(64)}"}""") else null }
        val t = Target(ddm.host, ddm.port, a.der, a.sha256, ddm.token)
        assertEquals("b".repeat(64), (client.registerNode(t, "a".repeat(64)) as RemoteResult.Ok).value.node)
        // Through the tunnel the computer is asked as localhost (its iroh side's TLS name and Host).
        assertEquals("https://localhost", t.copy(tunnelPort = 40000).baseUrl)
    }

    @Test
    fun cancelling_an_upload_deletes_it_on_the_computer() = runBlocking {
        val t = target()
        ddm.route = { r -> if (r.method == "DELETE") MockResponse.Builder().code(204).build() else null }
        assertTrue(client.uploadCancel(t, "u9") is RemoteResult.Ok)
        assertEquals("DELETE", ddm.requests.last().method)
        assertEquals("/api/upload/u9", ddm.requests.last().url.encodedPath)
    }

    @Test
    fun the_outbox_lists_files_and_links_and_takes_acknowledgements() = runBlocking {
        val t = target()
        ddm.route = { r ->
            when {
                r.url.encodedPath == "/api/outbox" -> json(
                    200,
                    """[{"id":"o1","name":"report.pdf","size":2048,"mime":"application/pdf","kind":"file"},
                                 {"id":"o2","name":"Sintel","kind":"link","url":"https://webtorrent.io/torrents/sintel.torrent","size":null,"mime":null}]""",
                )
                r.url.encodedPath == "/api/outbox/o1" && r.method == "DELETE" -> MockResponse.Builder().code(204).build()
                else -> null
            }
        }
        val items = (client.outbox(t) as RemoteResult.Ok).value
        assertEquals(2, items.size)
        assertFalse(items[0].isLink)
        assertEquals(2048L, items[0].size)
        assertTrue(items[1].isLink)
        assertEquals("https://webtorrent.io/torrents/sintel.torrent", items[1].url)
        assertTrue(client.outboxAck(t, "o1") is RemoteResult.Ok)
    }

    @Test
    fun events_come_by_name_and_comments_send_nothing() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/events") {
                MockResponse.Builder().code(200).addHeader("Content-Type", "text/event-stream")
                    .body("event: outbox\ndata: {}\n\n: keep-alive\n\n\nevent: list\ndata: 1\n\ndata: plain\n\n")
                    .build()
            } else {
                null
            }
        }
        val events = withTimeout(10_000) { client.events(t).toList() }
        assertEquals(listOf("outbox", "list", "message"), events.map { it.name })
        assertEquals(listOf("{}", "1", "plain"), events.map { it.data })
        assertEquals("text/event-stream", ddm.requests.last().headers["Accept"])
    }

    @Test
    fun an_upload_answer_event_says_which_file_and_the_persons_answer() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/events") {
                MockResponse.Builder().code(200).addHeader("Content-Type", "text/event-stream")
                    .body(
                        "event: upload-answer\ndata: {\"name\":\"Trip.mkv\",\"size\":6000000000,\"ok\":true}\n\n" +
                            "event: upload-answer\ndata: {\"name\":\"disk.iso\",\"size\":42,\"ok\":false}\n\n",
                    )
                    .build()
            } else {
                null
            }
        }
        val events = withTimeout(10_000) { client.events(t).toList() }
        assertEquals(listOf("upload-answer", "upload-answer"), events.map { it.name })
        assertEquals(UploadAnswer("Trip.mkv", 6_000_000_000, true), Uploading.answer(events[0].data))
        assertEquals(UploadAnswer("disk.iso", 42, false), Uploading.answer(events[1].data))
        assertNull(Uploading.answer("{}"))
        assertNull(Uploading.answer("not json"))
    }

    @Test
    fun the_new_upload_answers_have_their_own_failures() = runBlocking {
        val t = target()
        ddm.route = { q -> if (q.method == "POST") json(503, """{"error":"waiting for ok","code":"waiting-for-ok"}""") else null }
        assertEquals(Failure.WAITING_FOR_OK, (client.uploadStart(t, "a", 1, "x/y") as RemoteResult.Err).failure)
        ddm.route = { q -> if (q.method == "POST") json(403, """{"error":"refused","code":"refused"}""") else null }
        assertEquals(Failure.SAID_NO, (client.uploadStart(t, "a", 1, "x/y") as RemoteResult.Err).failure)
        ddm.route = { q -> if (q.method == "PUT") json(422, """{"error":"checksum mismatch","code":"checksum-mismatch"}""") else null }
        val r = client.uploadPiece(t, "u1", 0, 1, 1, ByteArrayInputStream(byteArrayOf(1))) {}
        assertEquals(Failure.DAMAGED, (r as RemoteResult.Err).failure)
        // DDM busy (no answer from the app) is still busy, not a question to its person.
        ddm.route = { q -> if (q.method == "POST") json(503, """{"error":"no answer","code":"no-answer"}""") else null }
        assertEquals(Failure.BUSY, (client.uploadStart(t, "a", 1, "x/y") as RemoteResult.Err).failure)
    }

    @Test
    fun versions_compare_by_number() {
        assertTrue(Updates.newer("v2.2.0", "2.1.9"))
        assertTrue(Updates.newer("2.10", "2.9.5"))
        assertFalse(Updates.newer("2.1.0", "2.1.0"))
        assertFalse(Updates.newer("v2.1.0-beta", "2.1.0"))
        assertFalse(Updates.newer("2.0.9", "2.1"))
    }

    /** The newest release from its page's address, never GitHub's API (its hourly limit is
     *  shared by everyone behind one address). */
    @Test
    fun the_release_page_names_the_newest_release() {
        val base = "https://github.com/Riskraptor/dannexdownloadmanager/releases"
        assertEquals("v2.4.1", Updates.tagIn("$base/tag/v2.4.1"))
        assertEquals("2.5.0-rc.1", Updates.tagIn("$base/tag/2.5.0-rc.1/"))
        assertEquals(null, Updates.tagIn(base))
        assertEquals(null, Updates.tagIn("$base/tag/latest"))
        assertEquals(null, Updates.tagIn("$base/tag/v1;rm"))
    }

    @Test
    fun the_folder_of_a_path() {
        assertEquals("C:\\Users\\me\\Downloads", folderOf("C:\\Users\\me\\Downloads\\a.jpg"))
        assertEquals("/home/me/Downloads", folderOf("/home/me/Downloads/b.tar.gz"))
        assertEquals("D:\\Videos", folderOf("D:\\Videos"))
    }
}
