package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * A post shared to a fake DDM: `POST /api/share` answers its `look`, `GET /api/share/{look}` how
 * it stands, in the shapes `crates/ipc/src/phone.rs` `PostLook` writes (and an older DDM's).
 */
class PostLookApiTest {
    private lateinit var ddm: FakeDdm
    private val client = RemoteClient()

    @Before
    fun up() {
        ddm = FakeDdm().start()
    }

    @After
    fun down() = ddm.close()

    private fun target(): Target = runBlocking {
        val a = (client.fetchAuthority(ddm.host, ddm.port) as RemoteResult.Ok).value
        Target(ddm.host, ddm.port, a.der, a.sha256, ddm.token)
    }

    private fun json(code: Int, body: String) =
        MockResponse.Builder().code(code).addHeader("Content-Type", "application/json").body(body).build()

    @Test
    fun a_post_is_answered_with_its_look_up_and_asked_about_by_it() = runBlocking {
        // As DDM 2.3 answers a post it looks up by itself, and as it writes PostLook.
        val looks = mapOf(
            "ab12" to """{"look":"ab12","state":"nothing","items":0,"photos":0,"videos":0,"started":false,"reason":"sign-in"}""",
            "cd34" to """{"look":"cd34","state":"found","items":5,"photos":4,"videos":1,"started":true,"title":"Ann - A trip"}""",
            "ef56" to """{"look":"ef56","state":"failed","items":0,"photos":0,"videos":0,"started":false,"title":"Ann","reason":"refused"}""",
        )
        ddm.route = { r ->
            val path = r.url.encodedPath
            when {
                path == "/api/share" -> json(200, """{"pending":true,"quality":"1080","post":true,"look":"ab12"}""")
                path.startsWith("/api/share/") -> looks[path.removePrefix("/api/share/")]?.let { json(200, it) }
                    ?: json(404, """{"error":"no such look-up","code":"no-such-look"}""")
                else -> null
            }
        }
        val t = target()
        val sent = client.share(t, ShareBody(url = "https://www.facebook.com/someone/posts/1", quality = "1080")) as RemoteResult.Ok
        assertTrue(sent.value.post && sent.value.pending)
        assertEquals("ab12", sent.value.look)

        // A reason is an answer, not an error (DDM's errors say `why`: PostLook says `reason`).
        val nothing = client.postLook(t, "ab12") as RemoteResult.Ok
        assertEquals(PostState.NOTHING, nothing.value.state)
        assertEquals(PostReason.SIGN_IN, nothing.value.reason)
        assertNull(nothing.value.title)
        val found = (client.postLook(t, "cd34") as RemoteResult.Ok).value
        assertEquals(listOf(5, 4, 1), listOf(found.items, found.photos, found.videos))
        assertTrue(found.started)
        assertEquals("Ann - A trip", found.title)
        assertEquals(PostReason.REFUSED, (client.postLook(t, "ef56") as RemoteResult.Ok).value.reason)
        assertEquals("GET", ddm.requests.last { it.url.encodedPath == "/api/share/ef56" }.method)

        // One DDM no longer knows (it was closed meanwhile): told apart from an older DDM.
        val gone = client.postLook(t, "zz99") as RemoteResult.Err
        assertEquals(PostLooks.NO_SUCH_LOOK, gone.code)
        assertEquals(404, gone.status)
    }

    @Test
    fun an_older_ddm_gives_no_look_up() = runBlocking {
        // DDM before 2.3: a post is sent and that is all it says; it has no GET /api/share/{look}.
        ddm.route = { r ->
            when (r.url.encodedPath) {
                "/api/share" -> json(200, """{"pending":true,"quality":"1080","post":true}""")
                else -> null
            }
        }
        val t = target()
        val sent = client.share(t, ShareBody(url = "https://www.instagram.com/p/abc/")) as RemoteResult.Ok
        assertNull(sent.value.look)
        assertTrue(sent.value.post)
        // Asked anyway (a DDM put back to an older version): not supported, no code to read.
        val old = client.postLook(t, "ab12") as RemoteResult.Err
        assertEquals(Failure.NOT_SUPPORTED, old.failure)
        assertFalse(old.code == PostLooks.NO_SUCH_LOOK)
    }

    @Test
    fun a_look_up_id_is_one_segment_of_the_address() = runBlocking {
        ddm.route = { r -> if (r.url.encodedPath.startsWith("/api/share/")) json(200, """{"look":"a b/c","state":"looking"}""") else null }
        val t = target()
        assertEquals(PostState.LOOKING, (client.postLook(t, "a b/c") as RemoteResult.Ok).value.state)
        assertEquals("/api/share/a%20b%2Fc", ddm.requests.last().url.encodedPath)
    }

    @Test
    fun a_torrent_answers_the_id_it_is_followed_by() = runBlocking {
        ddm.route = { r ->
            when (r.url.encodedPath) {
                "/api/add", "/api/torrent", "/api/share" -> json(200, """{"pending":true,"torrent":"t1"}""")
                "/api/share/t1" -> json(200, """{"look":"t1","state":"found","items":1,"started":true,"title":"Sintel"}""")
                else -> null
            }
        }
        val t = target()
        val magnet = "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10"
        assertEquals("t1", (client.add(t, magnet, null, null, true) as RemoteResult.Ok).value.torrent)
        assertEquals("t1", (client.torrent(t, byteArrayOf(1), null, null, true) as RemoteResult.Ok).value.torrent)
        val sent = client.share(t, ShareBody(url = magnet)) as RemoteResult.Ok
        assertEquals("t1", sent.value.torrent)
        assertNull("not a post", sent.value.look)
        assertEquals("Sintel", (client.postLook(t, "t1") as RemoteResult.Ok).value.title)
    }
}
