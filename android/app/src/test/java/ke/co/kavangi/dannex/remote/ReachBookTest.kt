package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/**
 * Where a computer is found, as it says (`GET /api/reach`), kept on the phone: what the tunnel
 * dials, the computer's other addresses at home, kept across starts; and the request itself,
 * against a fake DDM (an older one answers 404).
 */
class ReachBookTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val where = ReachAnswer(
        node = "ab".repeat(32),
        relay = "https://euc1-1.relay.n0.iroh.link./",
        addrs = listOf("192.168.88.10:51234", "[fd00::5]:51234", "41.90.1.2:51234"),
        home = listOf("192.168.88.10:8090", "[fd00::5]:8090", "10.0.0.7:8090"),
    )

    @Test
    fun the_tunnel_dials_the_relay_then_each_direct_address() {
        assertEquals(
            "https://euc1-1.relay.n0.iroh.link./\n192.168.88.10:51234\n[fd00::5]:51234\n41.90.1.2:51234",
            where.known(),
        )
        assertEquals("", ReachAnswer().known())
    }

    @Test
    fun at_home_the_other_addresses_are_the_ones_not_kept() {
        assertEquals(listOf("fd00::5" to 8090, "10.0.0.7" to 8090), where.homeElsewhere("192.168.88.10", 8090))
        assertEquals(listOf("192.168.88.10" to 8090, "10.0.0.7" to 8090), where.homeElsewhere("[FD00::5]", 8090))
        // Another port: every one of them.
        assertEquals(3, where.homeElsewhere("192.168.88.10", 9000).size)
    }

    @Test
    fun addresses_are_read_strictly() {
        assertEquals("1.2.3.4" to 80, ReachAnswer.hostPort("1.2.3.4:80"))
        assertEquals("fd00::5" to 80, ReachAnswer.hostPort("[fd00::5]:80"))
        assertNull(ReachAnswer.hostPort("fd00::5:80"))
        assertNull(ReachAnswer.hostPort("1.2.3.4"))
        assertNull(ReachAnswer.hostPort("1.2.3.4:0"))
        assertNull(ReachAnswer.hostPort(":80"))
    }

    @Test
    fun kept_across_starts_and_changes_told() {
        val file = File(folder.root, "reach.json")
        val book = ReachBook(file)
        assertTrue(book.put("pc", where, 5))
        assertFalse("the same again is no change", book.put("pc", where, 6))
        val again = ReachBook(file)
        assertEquals(where, again.get("pc"))
        assertEquals(6, again.at("pc"))
        assertTrue(again.put("pc", where.copy(relay = null), 7))
        again.drop("pc")
        assertNull(ReachBook(file).get("pc"))
        // A file that isn't one: nothing kept, nothing thrown.
        file.writeText("{")
        assertNull(ReachBook(file).get("pc"))
    }

    @Test
    fun the_computer_says_where_it_is_and_an_older_one_is_told_apart() = runBlocking {
        val ddm = FakeDdm().start()
        try {
            val client = RemoteClient()
            val ca = (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value
            val t = Target(ddm.host, ddm.port, ca.der, ca.sha256, ddm.token)
            val body = RemoteJson.encodeToString(ReachAnswer.serializer(), where)
            ddm.route = { r ->
                if (r.url.encodedPath == "/api/reach") MockResponse.Builder().code(200).addHeader("Content-Type", "application/json").body(body).build() else null
            }
            assertEquals(where, (client.reach(t) as RemoteResult.Ok).value)
            ddm.route = { r ->
                if (r.url.encodedPath == "/api/reach") MockResponse.Builder().code(404).addHeader("Content-Type", "application/json").body("""{"error":"not found","code":"not-found"}""").build() else null
            }
            assertEquals(Failure.NOT_SUPPORTED, (client.reach(t) as RemoteResult.Err).failure)
        } finally {
            ddm.close()
        }
    }
}
