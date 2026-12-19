package ke.co.kavangi.dannex.downloads

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.IOException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** Requests end with what asked for them, and not a moment sooner. */
class CallsTest {
    private val server = MockWebServer()
    private val http = OkHttpClient()
    private val calls = Calls()

    @Before
    fun up() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse = MockResponse.Builder().code(200).body("here").apply {
                if (request.url.encodedPath == "/slow") headersDelay(4, TimeUnit.SECONDS)
            }.build()
        }
        server.start()
    }

    @After
    fun down() = server.close()

    private fun get(path: String) = calls.answer(http.newCall(Request.Builder().url(server.url(path)).build())).use { it.body.string() }

    private fun ms(block: () -> Unit): Long {
        val began = System.nanoTime()
        block()
        return (System.nanoTime() - began) / 1_000_000
    }

    @Test
    fun what_is_launched_goes_on_after_the_launching() {
        val got = AtomicInteger()
        runBlocking(Dispatchers.IO) {
            calls.during {
                repeat(4) {
                    launch {
                        delay(50)
                        if (get("/quick") == "here") got.incrementAndGet()
                    }
                }
            }
        }
        assertEquals(4, got.get())
    }

    @Test
    fun one_that_fails_ends_the_others() {
        val took = ms {
            val e = runCatching {
                runBlocking(Dispatchers.IO) {
                    calls.during {
                        launch { get("/slow") }
                        launch {
                            delay(300)
                            throw IOException("refused")
                        }
                    }
                }
            }.exceptionOrNull()
            assertEquals("refused", e?.message)
        }
        assertTrue("$took ms", took < 3_000)
    }

    @Test
    fun stopped_means_at_once() {
        val took = ms {
            runBlocking(Dispatchers.IO) {
                val job = launch { runCatching { calls.during { launch { get("/slow") } } } }
                delay(300)
                job.cancelAndJoin()
            }
        }
        assertTrue("$took ms", took < 3_000)
    }
}
