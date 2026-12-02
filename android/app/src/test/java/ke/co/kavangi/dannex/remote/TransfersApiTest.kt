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
import java.io.ByteArrayOutputStream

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
                    """{"results":[{"infohash":"ABCDEF0123456789ABCDEF0123456789ABCDEF01","name":"Sintel","size":129241752,"seeders":40,"leechers":3,
                       "magnet":"magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01","files":2,"type":"video"}],
                       "page":1,"pages":3,"total":61}""",
                )
            } else {
                null
            }
        }
        val page = (client.search(t, SearchQuery("sintel", type = "video", min = 1000, sort = "seeders", page = 1)) as RemoteResult.Ok).value
        assertEquals(1, page.hits.size)
        val h = page.hits[0]
        assertEquals("abcdef0123456789abcdef0123456789abcdef01", h.hash)
        assertEquals(40, h.seeders)
        assertEquals(2, h.files)
        assertEquals(3, page.pages)
        assertEquals(61, page.total)
        val req = ddm.requests.last { it.url.encodedPath == "/api/search" }
        assertEquals("sintel", req.url.queryParameter("q"))
        assertEquals("video", req.url.queryParameter("type"))
        assertEquals("1000", req.url.queryParameter("min"))
        assertNull(req.url.queryParameter("max"))
        assertEquals("seeders", req.url.queryParameter("sort"))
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
    fun an_older_ddm_without_search_is_not_supported() = runBlocking {
        val t = target()
        val r = client.search(t, SearchQuery("x"))
        assertEquals(Failure.NOT_SUPPORTED, (r as RemoteResult.Err).failure)
    }

    @Test
    fun a_results_files_and_trackers() = runBlocking {
        val t = target()
        ddm.route = { r ->
            if (r.url.encodedPath == "/api/search/abc") {
                json(200, """{"infohash":"abc","name":"Open Movie Night","files":[{"path":"a/one.mkv","size":10},{"name":"two.srt","length":2}],"trackers":["udp://t.test:1"]}""")
            } else {
                null
            }
        }
        val d = (client.searchDetail(t, "abc") as RemoteResult.Ok).value
        assertEquals(listOf("a/one.mkv" to 10L, "two.srt" to 2L), d.files)
        assertEquals(listOf("udp://t.test:1"), d.trackers)
    }

    @Test
    fun a_file_goes_up_in_pieces_and_the_computer_says_where_it_saved_it() = runBlocking {
        val t = target()
        val got = ByteArrayOutputStream()
        val ranges = mutableListOf<String>()
        ddm.route = { r ->
            when {
                r.url.encodedPath == "/api/upload" && r.method == "POST" -> json(200, """{"id":"u1"}""")
                r.url.encodedPath == "/api/upload/u1" && r.method == "GET" -> json(200, """{"have":${got.size()}}""")
                r.url.encodedPath == "/api/upload/u1" && r.method == "PUT" -> {
                    ranges += r.headers["Content-Range"].orEmpty()
                    r.body?.let { got.write(it.toByteArray()) }
                    if (got.size() == 10) json(200, """{"have":10,"saved":"C:\\Users\\t\\Downloads\\a.bin"}""") else json(200, """{"have":${got.size()}}""")
                }
                else -> null
            }
        }
        val bytes = ByteArray(10) { it.toByte() }
        val id = (client.uploadStart(t, "a.bin", 10, "application/octet-stream") as RemoteResult.Ok).value
        assertEquals("u1", id)
        val start = ddm.requests.last { it.url.encodedPath == "/api/upload" }
        assertEquals("""{"name":"a.bin","size":10,"mime":"application/octet-stream"}""", start.body?.utf8())
        assertEquals(0L, (client.uploadHave(t, id) as RemoteResult.Ok).value)
        val input = ByteArrayInputStream(bytes)
        var reported = 0L
        val first = client.uploadPiece(t, id, 0, 6, 10, input) { reported += it }
        assertNull((first as RemoteResult.Ok).value)
        // Taken up again where the computer says it is.
        val have = (client.uploadHave(t, id) as RemoteResult.Ok).value
        assertEquals(6L, have)
        val last = client.uploadPiece(t, id, have, 4, 10, input) { reported += it }
        assertEquals("C:\\Users\\t\\Downloads\\a.bin", (last as RemoteResult.Ok).value)
        assertEquals(listOf("bytes 0-5/10", "bytes 6-9/10"), ranges)
        assertArrayEquals(bytes, got.toByteArray())
        assertEquals(10L, reported)
        assertEquals("C:\\Users\\t\\Downloads", folderOf(last.value!!))
    }

    @Test
    fun a_full_disk_on_the_computer_is_said() = runBlocking {
        val t = target()
        ddm.route = { r -> if (r.method == "PUT") json(507, """{"why":"no-space"}""") else null }
        val r = client.uploadPiece(t, "u1", 0, 3, 3, ByteArrayInputStream(byteArrayOf(1, 2, 3))) {}
        assertEquals(Failure.NO_SPACE, (r as RemoteResult.Err).failure)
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
                    """{"items":[{"id":"o1","name":"report.pdf","size":2048,"mime":"application/pdf","kind":"file"},
                                 {"id":"o2","name":"Sintel","kind":"link","url":"https://webtorrent.io/torrents/sintel.torrent"}]}""",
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
        val names = withTimeout(10_000) { client.events(t).toList() }
        assertEquals(listOf("outbox", "list", "message"), names)
        assertEquals("text/event-stream", ddm.requests.last().headers["Accept"])
    }

    @Test
    fun versions_compare_by_number() {
        assertTrue(Updates.newer("v2.2.0", "2.1.9"))
        assertTrue(Updates.newer("2.10", "2.9.5"))
        assertFalse(Updates.newer("2.1.0", "2.1.0"))
        assertFalse(Updates.newer("v2.1.0-beta", "2.1.0"))
        assertFalse(Updates.newer("2.0.9", "2.1"))
    }

    @Test
    fun the_folder_of_a_path() {
        assertEquals("C:\\Users\\me\\Downloads", folderOf("C:\\Users\\me\\Downloads\\a.jpg"))
        assertEquals("/home/me/Downloads", folderOf("/home/me/Downloads/b.tar.gz"))
        assertEquals("D:\\Videos", folderOf("D:\\Videos"))
    }
}
