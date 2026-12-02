package ke.co.kavangi.dannex

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.downloads.SpeedLimiter
import ke.co.kavangi.dannex.downloads.Transfer
import ke.co.kavangi.dannex.player.PlaybackService
import ke.co.kavangi.dannex.player.PlayerActivity
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Target
import ke.co.kavangi.dannex.share.ShareActivity
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.TimeUnit
import kotlin.random.Random

/**
 * On the phone itself: the share sheet, the pinned TLS of pairing with the phone's own TLS
 * stack, a multi-connection download onto its storage, and the player. Files go to a test folder
 * of the app's own (removed at the end), never to the person's.
 */
@RunWith(AndroidJUnit4::class)
class OnPhoneTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()
    private val folder = File(context.getExternalFilesDir(null), "ddm-test").apply { mkdirs() }

    @After
    fun clean() {
        folder.deleteRecursively()
    }

    @Test
    fun a_tiktok_share_shows_its_link() {
        val text = "Watch this video on TikTok Lite! https://vm.tiktok.com/ZMtest123/ #fyp"
        val i = Intent(context, ShareActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, text)
        ActivityScenario.launch<ShareActivity>(i).use {
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("vm.tiktok.com", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithText(context.getString(R.string.share_title)).assertExists()
        }
    }

    @Test
    fun pairing_pins_the_authority_with_the_phones_tls() = runBlocking {
        val root = HeldCertificate.Builder().certificateAuthority(1).commonName("Dannex Download Manager (PHONE-TEST)").build()
        val issuer = HeldCertificate.Builder().certificateAuthority(0).commonName("DDM issuer").signedBy(root).build()
        val leaf = HeldCertificate.Builder().commonName("ddm").addSubjectAlternativeName("localhost")
            .addSubjectAlternativeName("127.0.0.1").signedBy(issuer).build()
        val server = MockWebServer()
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(leaf, issuer.certificate).build().sslSocketFactory())
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse = when (request.url.encodedPath) {
                "/ca.crt" -> MockResponse.Builder().body(Buffer().write(root.certificate.encoded)).build()
                "/api/pair" -> MockResponse.Builder().body("""{"token":"t-1","id":"phone-1","name":"Phone"}""").build()
                "/api/list" -> if (request.headers["Authorization"] == "Bearer t-1") {
                    MockResponse.Builder().body("""{"downloads":[],"speed":0,"queues":[],"categories":[],"free":1,"sent":[]}""").build()
                } else {
                    MockResponse.Builder().code(401).body("""{"code":"not-paired"}""").build()
                }
                else -> MockResponse.Builder().code(404).build()
            }
        }
        server.start()
        try {
            val client = RemoteClient()
            val a = (client.fetchAuthority("127.0.0.1", server.port) as RemoteResult.Ok).value
            assertEquals("PHONE-TEST", ke.co.kavangi.dannex.remote.Trust.computerName(a.der))
            val paired = client.pair("127.0.0.1", server.port, a, "12345678", "Test phone")
            assertEquals("t-1", (paired as RemoteResult.Ok).value.token)
            val list = client.list(Target("127.0.0.1", server.port, a.der, a.sha256, "t-1"))
            assertTrue(list is RemoteResult.Ok)
        } finally {
            server.close()
        }
    }

    @Test
    fun a_download_uses_several_connections_and_is_whole() = runBlocking {
        val data = Random(3).nextBytes(8 * 1024 * 1024)
        val server = MockWebServer()
        val ranges = java.util.concurrent.ConcurrentLinkedQueue<String>()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val r = request.headers["Range"]?.removePrefix("bytes=") ?: return MockResponse.Builder().body(Buffer().write(data)).build()
                ranges += r
                val from = r.substringBefore('-').toInt()
                val to = r.substringAfter('-').toIntOrNull() ?: (data.size - 1)
                return MockResponse.Builder().code(206).addHeader("ETag", "\"x\"")
                    .addHeader("Content-Range", "bytes $from-$to/${data.size}")
                    .body(Buffer().write(data, from, to - from + 1))
                    .throttleBody(256 * 1024, 20, TimeUnit.MILLISECONDS)
                    .build()
            }
        }
        server.start()
        try {
            val storage = ke.co.kavangi.dannex.downloads.Storage(context)
            val t = Transfer(
                http = OkHttpClient(), limiter = SpeedLimiter(), storage = storage, userAgent = "ddm-test",
                connections = 8, inUse = { emptySet() }, report = {}, persist = {},
            )
            val out = withTimeout(120_000) {
                t.run(DownloadEntity(url = server.url("/open-movie.bin").toString(), fileName = "download", dir = folder.path))
            }
            val done = (out as Transfer.Outcome.Done).item
            assertArrayEquals(data, File(folder, done.fileName).readBytes())
            assertTrue("parts: $ranges", ranges.size >= 8)
            assertTrue(File(folder, done.fileName + ".ddm.part").exists().not())
        } finally {
            server.close()
        }
    }

    @Test
    fun the_player_plays_a_file() {
        // Two seconds of a quiet tone, made here: nothing of the person's is opened.
        val wav = File(folder, "tone.wav").apply { writeBytes(tone(seconds = 2)) }
        val uri: Uri = Uri.fromFile(wav)
        PlayerActivity.play(InstrumentationRegistry.getInstrumentation().targetContext.applicationContext, uri, "tone.wav")
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val controller = MediaController.Builder(context, token).buildAsync().get(10, TimeUnit.SECONDS)
        try {
            val deadline = System.currentTimeMillis() + 10_000
            var played = false
            while (System.currentTimeMillis() < deadline && !played) {
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    played = controller.playbackState == Player.STATE_ENDED || controller.currentPosition > 300
                }
                Thread.sleep(200)
            }
            assertTrue("the player moved on", played)
        } finally {
            InstrumentationRegistry.getInstrumentation().runOnMainSync {
                controller.stop()
                controller.release()
            }
        }
    }

    private fun tone(seconds: Int, rate: Int = 22050): ByteArray {
        val samples = rate * seconds
        val b = ByteBuffer.allocate(44 + samples * 2).order(ByteOrder.LITTLE_ENDIAN)
        b.put("RIFF".toByteArray()).putInt(36 + samples * 2).put("WAVE".toByteArray())
        b.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(rate).putInt(rate * 2).putShort(2).putShort(16)
        b.put("data".toByteArray()).putInt(samples * 2)
        for (i in 0 until samples) b.putShort((Math.sin(2 * Math.PI * 440 * i / rate) * 800).toInt().toShort())
        return b.array()
    }
}
