package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap

/**
 * Posts shared to a computer, followed until its DDM says what it found in them: DDM 2.3 and later
 * answer `POST /api/share` for a post with a `look`, asked about with `GET /api/share/{look}`
 * (and told at once by `event: post` while its events are heard, [heard]). The share sheet shows
 * each as it goes; one that ends while no screen shows it is said in a notification ([onEnded]).
 * An older DDM gives no `look`: nothing to follow, the post was sent and that is all it says.
 * A torrent is followed the same way (DDM 2.5 and later, [AddAnswer.torrent]): the computer reads
 * it before it adds it, a magnet link for minutes, and says when it is in the list or why not.
 */
class PostLooks(
    private val scope: CoroutineScope,
    /** Ask computer `computer` how look-up `look` stands. */
    private val ask: suspend (computer: String, look: String) -> RemoteResult<PostLook>,
    /** What the computers' events say of look-ups (computer, answer). */
    told: Flow<Pair<String, PostLook>>,
    private val onEnded: (Followed) -> Unit,
    private val pace: Pace = Pace(),
    /** One let go with no answer (an older DDM, unpaired, nothing heard in time). */
    private val onDropped: (Followed) -> Unit = {},
    /** The clock [Pace] is counted on (the tests' own). */
    private val now: () -> Long = System::currentTimeMillis,
) {
    /** How often to ask: often for the first minute (a post is mostly read by then), then less,
     *  and not after [giveUpMs] (the computer's helpers stop well before). */
    data class Pace(
        val firstMs: Long = 1_500,
        val laterMs: Long = 5_000,
        val fastForMs: Long = 60_000,
        val giveUpMs: Long = 10 * 60_000,
    )

    /** One post (or [torrent]) followed: the computer it went to, what was sent, how it stands. */
    data class Followed(
        val computer: String,
        val name: String,
        val look: String,
        val share: ShareBody,
        val answer: PostLook = PostLook(look = look),
        val torrent: Boolean = false,
    ) {
        /** It ended: anything but looking, and not found with more to come ([PostLook.more]). */
        val ended: Boolean get() = answer.state != PostState.LOOKING && !answer.more

        /** The post's address, or the magnet link, as it was sent; empty for a .torrent file. */
        val link: String get() = share.url.ifEmpty { share.text }

        /** What its notification goes by: the same for the same link sent again. */
        val key: String get() = link.ifEmpty { look }
    }

    private val _followed = MutableStateFlow<Map<String, Followed>>(emptyMap())

    /** Every post followed now, and the last that ended, by look-up id. */
    val followed: StateFlow<Map<String, Followed>> = _followed.asStateFlow()

    /** How many screens show each look-up (a plain map under its own lock: Android 6 has no
     *  ConcurrentHashMap.merge). */
    private val watched = HashMap<String, Int>()
    private val jobs = ConcurrentHashMap<String, Job>()

    init {
        scope.launch { told.collect { (computer, answer) -> heard(computer, answer) } }
    }

    /** Follow what the computer [computer] (called [name]) answered [share] with: the post it looks
     *  up, or the torrent it reads; an answer with neither has nothing more to say. */
    fun follow(computer: String, name: String, answer: AddAnswer, share: ShareBody) {
        val look = answer.look
        if (look != null) follow(computer, name, look, share)
        else answer.torrent?.let { follow(computer, name, it, share, torrent = true) }
    }

    /** Follow look-up [look] of a post or a [torrent] sent to computer [computer] (called [name]). */
    fun follow(computer: String, name: String, look: String, share: ShareBody, torrent: Boolean = false) {
        if (look.isEmpty()) return
        _followed.update { m -> trimmed(m + (look to (m[look] ?: Followed(computer, name, look, share, torrent = torrent)))) }
        if (jobs[look]?.isActive == true) return
        jobs[look] = scope.launch {
            val start = now()
            while (_followed.value[look]?.ended == false) {
                val since = now() - start
                if (since > pace.giveUpMs) {
                    // Nothing heard in time: no answer is made up; the post was sent.
                    drop(look)
                    break
                }
                delay(if (since < pace.fastForMs) pace.firstMs else pace.laterMs)
                if (_followed.value[look]?.ended != false) break
                when (val r = ask(computer, look)) {
                    is RemoteResult.Ok -> if (r.value.look.isEmpty() || r.value.look == look) heard(computer, r.value.copy(look = look))
                    is RemoteResult.Err -> when {
                        // DDM no longer knows it: it was closed before it finished; what it had added
                        // by then (found, more to come) is what came of it, else nothing was.
                        r.code == NO_SUCH_LOOK -> {
                            val had = _followed.value[look]?.answer
                            end(look, if (had?.more == true) had.copy(more = false) else PostLook(look = look, state = PostState.FAILED, reason = PostReason.STOPPED))
                        }
                        // An older DDM there now, or this phone unpaired: nothing more to hear.
                        r.failure == Failure.NOT_SUPPORTED || r.failure == Failure.NOT_PAIRED -> {
                            drop(look)
                            break
                        }
                        // Out of reach for a moment: asked again.
                        else -> Unit
                    }
                }
            }
            jobs.remove(look)
        }
    }

    /** What computer [computer] said of a look-up, asked or told. */
    fun heard(computer: String, answer: PostLook) {
        val f = _followed.value[answer.look] ?: return
        if (f.computer != computer) return
        if (answer.state == PostState.LOOKING) return
        // What it found first: shown at once, followed on until the whole post is said.
        if (answer.more) {
            _followed.update { m -> val g = m[answer.look]; if (g == null || g.ended) m else m + (answer.look to g.copy(answer = answer)) }
            return
        }
        end(answer.look, answer)
    }

    private fun end(look: String, answer: PostLook) {
        var ended: Followed? = null
        _followed.update { m ->
            val f = m[look]
            if (f == null || f.ended) m else trimmed(m + (look to f.copy(answer = answer).also { ended = it }))
        }
        val e = ended ?: return
        if (!isWatched(look)) onEnded(e)
    }

    private fun drop(look: String) {
        var dropped: Followed? = null
        _followed.update { m -> dropped = m[look]; m - look }
        dropped?.let(onDropped)
    }

    /** A screen shows look-up [look]: its end is seen there, not said in a notification. */
    fun watch(look: String) {
        synchronized(watched) { watched[look] = (watched[look] ?: 0) + 1 }
    }

    /** That screen no longer shows it: an end from now on is said in a notification. */
    fun unwatch(look: String) {
        synchronized(watched) {
            val n = watched[look] ?: return
            if (n > 1) watched[look] = n - 1 else watched.remove(look)
        }
    }

    fun isWatched(look: String): Boolean = synchronized(watched) { (watched[look] ?: 0) > 0 }

    /** The ones that ended beyond the last [KEEP_ENDED] are let go (the ones looking stay). */
    private fun trimmed(m: Map<String, Followed>): Map<String, Followed> {
        val ended = m.values.filter { it.ended }
        if (ended.size <= KEEP_ENDED) return m
        val drop = ended.take(ended.size - KEEP_ENDED).map { it.look }.toSet()
        return m.filterKeys { it !in drop }
    }

    companion object {
        /** `404 {"code":"no-such-look"}`: the computer doesn't know that look-up. */
        const val NO_SUCH_LOOK = "no-such-look"
        const val KEEP_ENDED = 20
    }
}

/** An `event: post`'s data: a [PostLook], or null when it isn't one. */
fun postAnswer(data: String): PostLook? =
    runCatching { RemoteJson.decodeFromString(PostLook.serializer(), data) }.getOrNull()?.takeIf { it.look.isNotEmpty() }
