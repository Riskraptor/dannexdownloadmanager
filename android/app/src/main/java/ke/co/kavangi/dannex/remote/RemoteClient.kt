package ke.co.kavangi.dannex.remote

import ke.co.kavangi.dannex.data.ComputerEntity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.JsonObject
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.security.cert.X509Certificate
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import javax.net.ssl.SSLException

/** A computer to talk to: where it is, what to trust for it, and the token it gave this phone. */
data class Target(
    val host: String,
    val port: Int,
    val caDer: ByteArray,
    val caSha256: String,
    val token: String?,
    /** The tunnel's local port when the computer is reached from anywhere; 0 on the local network. */
    val tunnelPort: Int = 0,
) {
    /**
     * Its address: the home network's, or through the tunnel `https://localhost` (DDM's iroh side
     * takes TLS for the name `localhost` and `Host: localhost`, the authority pinned as at home).
     */
    val baseUrl get() = if (tunnelPort > 0) "https://localhost" else PairingLink.baseUrl(host, port)

    override fun equals(other: Any?) = other is Target && other.host == host && other.port == port &&
        other.caSha256 == caSha256 && other.token == token && other.tunnelPort == tunnelPort

    override fun hashCode() = caSha256.hashCode()
}

/** The authority a computer gave while pairing, with the certificate chain it showed. */
class Authority(val der: ByteArray, val sha256: String, val chain: List<X509Certificate>) {
    /** The server certificate's fingerprint, as DDM's Options → Remote shows it. */
    val serverFingerprint: String?
        get() = chain.firstOrNull()?.let { PairingLink.fingerprint(Trust.sha256Hex(it.encoded)) }
}

/**
 * Requests to paired computers' DDM (`crates/remote`): HTTPS trusting each computer's own
 * authority alone, `Authorization: Bearer <token>`, JSON in and out, never an `Origin` header.
 */
class RemoteClient(base: OkHttpClient? = null, sockets: javax.net.SocketFactory? = null) {

    /** One pool and one set of threads for every computer; each gets its own trust. */
    val base: OkHttpClient = base ?: OkHttpClient.Builder()
        .connectTimeout(5, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .writeTimeout(30, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
        .apply { sockets?.let(::socketFactory) }
        .build()

    private val pinned = ConcurrentHashMap<String, OkHttpClient>()

    /** The client trusting [caDer] (made once per authority). */
    fun clientFor(caSha256: String, caDer: ByteArray): OkHttpClient =
        pinned.getOrPut(caSha256) { Trust.pinnedClient(base, caDer) }

    fun clientFor(t: Target): OkHttpClient {
        if (t.tunnelPort <= 0) return clientFor(t.caSha256, t.caDer)
        // Through the tunnel: the computer is proven by its iroh id and its authority alone is
        // trusted, so the certificate needn't name an address it may no longer have.
        return pinned.getOrPut("${t.caSha256}@${t.tunnelPort}") {
            clientFor(t.caSha256, t.caDer).newBuilder()
                .socketFactory(TunnelSocketFactory(t.tunnelPort))
                .hostnameVerifier { _, _ -> true }
                .connectTimeout(20, TimeUnit.SECONDS)
                .build()
        }
    }

    // ---- pairing ------------------------------------------------------------------------------

    /**
     * `GET /ca.crt` on a connection that accepts any certificate, for this one request: the
     * authority is checked against the pairing code's pin (or the person's eyes) before it is
     * trusted for anything.
     */
    suspend fun fetchAuthority(host: String, port: Int): RemoteResult<Authority> = withContext(Dispatchers.IO) {
        val recorder = Trust.Recorder()
        val client = Trust.bootstrapClient(base, recorder)
        val url = "${PairingLink.baseUrl(host, port)}/ca.crt"
        try {
            client.newCall(Request.Builder().url(url).build()).execute().use { res ->
                val bytes = res.body.bytes()
                if (!res.isSuccessful || bytes.isEmpty() || bytes.size > 64 * 1024) {
                    return@withContext RemoteResult.Err(Failure.UNTRUSTED, status = res.code)
                }
                // It must be a certificate, and the one that vouches for the server it came from.
                val chain = recorder.chain
                val cert = runCatching { Trust.certificate(bytes) }.getOrNull()
                    ?: return@withContext RemoteResult.Err(Failure.UNTRUSTED)
                if (cert.basicConstraints < 0 || !Trust.chainsTo(chain, bytes)) {
                    return@withContext RemoteResult.Err(Failure.UNTRUSTED)
                }
                RemoteResult.Ok(Authority(bytes, Trust.sha256Hex(bytes), chain))
            }
        } catch (e: IOException) {
            RemoteResult.Err(failureOf(e))
        }
    }

    suspend fun pair(host: String, port: Int, ca: Authority, code: String, phoneName: String, node: String? = null): RemoteResult<PairAnswer> {
        val t = Target(host, port, ca.der, ca.sha256, null)
        return call(t, "/api/pair", jsonBody(PairBody.serializer(), PairBody(code, phoneName, node)), PairAnswer.serializer())
    }

    /** This phone's NodeId, for a computer paired before the phone had one: DDM's own back. */
    suspend fun registerNode(t: Target, node: String) =
        call(t, "/api/node", jsonBody(NodeBody.serializer(), NodeBody(node)), NodeAnswer.serializer())

    // ---- a paired computer --------------------------------------------------------------------

    /** The computer's list; [deadlineMs] > 0 bounds it and lets it be cancelled at once. */
    suspend fun list(t: Target, deadlineMs: Long = 0) = call(t, "/api/list", null, ListAnswer.serializer(), deadlineMs = deadlineMs)

    /** Where the computer is found now (a DDM older than 2.4 answers 404: [Failure.NOT_SUPPORTED]). */
    suspend fun reach(t: Target) = call(t, "/api/reach", null, ReachAnswer.serializer(), deadlineMs = 10_000)

    suspend fun add(t: Target, url: String, category: String?, queue: String?, start: Boolean) =
        call(t, "/api/add", jsonBody(AddBody.serializer(), AddBody(url, category, queue, start)), AddAnswer.serializer())

    suspend fun torrent(t: Target, bytes: ByteArray, category: String?, queue: String?, start: Boolean): RemoteResult<AddAnswer> {
        if (bytes.size > MAX_TORRENT) return RemoteResult.Err(Failure.TOO_LARGE)
        val url = "${t.baseUrl}/api/torrent".toHttpUrlOrNull()!!.newBuilder().apply {
            category?.takeIf { it.isNotEmpty() }?.let { addQueryParameter("category", it) }
            queue?.takeIf { it.isNotEmpty() }?.let { addQueryParameter("queue", it) }
            addQueryParameter("start", start.toString())
        }.build()
        return call(t, "${url.encodedPath}?${url.encodedQuery}", bytes.toRequestBody(TORRENT), AddAnswer.serializer())
    }

    suspend fun act(t: Target, action: String, ids: List<Long>) =
        call(t, "/api/act", jsonBody(ActBody.serializer(), ActBody(action, ids)), ActAnswer.serializer())

    suspend fun queue(t: Target, name: String, start: Boolean) =
        call(t, "/api/queue", jsonBody(QueueBody.serializer(), QueueBody(name, start)), ActAnswer.serializer())

    suspend fun share(t: Target, body: ShareBody) =
        call(t, "/api/share", jsonBody(ShareBody.serializer(), body), AddAnswer.serializer())

    /** How the look-up of a post shared to [t] stands ([look]: the share's answer's). */
    suspend fun postLook(t: Target, look: String): RemoteResult<PostLook> {
        val path = "${t.baseUrl}/api/share".toHttpUrlOrNull()!!.newBuilder().addPathSegment(look).build().encodedPath
        return call(t, path, null, PostLook.serializer())
    }

    suspend fun sentDone(t: Target, id: String) =
        call<Unit>(t, "/api/sent/done", jsonBody(SentDoneBody.serializer(), SentDoneBody(id)), null)

    suspend fun forget(t: Target) = call<Unit>(t, "/api/forget", ByteArray(0).toRequestBody(null), null)

    /** A request with this computer's token, for the player and the phone's downloads. */
    fun authorized(t: Target, url: String): Request.Builder =
        Request.Builder().url(url).apply { t.token?.let { header("Authorization", "Bearer $it") } }

    /**
     * Why download [id]'s file can't be read now (`GET /api/file/{id}` asked for one byte): `gone`
     * (moved or deleted), `not-ready` (not far enough yet), `no-such-download`, or null when it can.
     */
    suspend fun fileProblem(t: Target, id: Long): String? = withContext(Dispatchers.IO) {
        val req = authorized(t, "${t.baseUrl}/api/file/$id").header("Range", "bytes=0-0").build()
        runCatching {
            clientFor(t).newCall(req).execute().use { res ->
                if (res.isSuccessful) return@use null
                val o = runCatching { RemoteJson.parseToJsonElement(res.body.string()) as? JsonObject }.getOrNull()
                (o?.get("code") as? kotlinx.serialization.json.JsonPrimitive)?.content ?: "http-${res.code}"
            }
        }.getOrElse { "unreachable" }
    }

    // ---- plumbing -----------------------------------------------------------------------------

    internal fun <T> jsonBody(s: KSerializer<T>, v: T): RequestBody =
        RemoteJson.encodeToString(s, v).toRequestBody(JSON)

    /**
     * [path] (with its query) on [t]; a POST with [body] when given; [s] decodes the answer.
     * [deadlineMs] (a question, never an action): the whole request answered within it, else
     * [Failure.UNREACHABLE]; and dropped the moment its coroutine is cancelled (a newer search,
     * the screen gone), its connection closed, rather than left to run out in the background
     * while the next one waits.
     */
    internal suspend fun <T> call(
        t: Target,
        path: String,
        body: RequestBody?,
        s: KSerializer<T>?,
        method: String? = null,
        deadlineMs: Long = 0,
    ): RemoteResult<T> =
        withContext(Dispatchers.IO) {
            val req = authorized(t, t.baseUrl + path).apply {
                when {
                    method != null -> method(method, body)
                    body != null -> post(body)
                }
            }.build()
            try {
                val call = clientFor(t).newCall(req)
                val response = if (deadlineMs > 0) {
                    call.timeout().timeout(deadlineMs, TimeUnit.MILLISECONDS)
                    call.await()
                } else {
                    call.execute()
                }
                response.use { res ->
                    val text = res.body.string()
                    val element = runCatching { RemoteJson.parseToJsonElement(text) }.getOrNull()
                    val obj = element as? JsonObject
                    // DDM answers its own errors (the remote control off, an unknown queue) with
                    // 200 and an ErrorAnswer: an error all the same.
                    if (!res.isSuccessful || obj?.containsKey("error") == true || obj?.containsKey("why") == true) {
                        val err = obj?.let { runCatching { RemoteJson.decodeFromJsonElement(ApiError.serializer(), it) }.getOrNull() }
                        val code = err?.code ?: err?.why
                        return@use RemoteResult.Err(failureOf(code, res.code), code, err?.left, res.code)
                    }
                    @Suppress("UNCHECKED_CAST")
                    val value: T = if (s == null) Unit as T else RemoteJson.decodeFromJsonElement(s, element ?: JsonObject(emptyMap()))
                    RemoteResult.Ok(value)
                }
            } catch (e: IOException) {
                if (t.tunnelPort > 0) android.util.Log.i("DdmReach", "through the tunnel: $e (${e.cause})")
                RemoteResult.Err(failureOf(e))
            } catch (e: kotlinx.serialization.SerializationException) {
                RemoteResult.Err(Failure.OTHER, "bad-answer")
            } catch (e: IllegalArgumentException) {
                RemoteResult.Err(Failure.OTHER, "bad-answer")
            }
        }

    /** The call, its coroutine suspended meanwhile; cancelling the coroutine cancels the call. */
    private suspend fun Call.await(): Response = suspendCancellableCoroutine { cont ->
        cont.invokeOnCancellation { cancel() }
        enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                if (cont.isActive) cont.resumeWithException(e)
            }

            override fun onResponse(call: Call, response: Response) {
                cont.resume(response) { _, r, _ -> r.close() }
            }
        })
    }

    companion object {
        /** The largest .torrent DDM takes (`crates/remote/src/http.rs` MAX_TORRENT). */
        const val MAX_TORRENT = 10 shl 20
        private val JSON = "application/json".toMediaType()
        private val TORRENT = "application/x-bittorrent".toMediaType()

        fun target(c: ComputerEntity, token: String?, tunnelPort: Int = 0) =
            Target(c.host, c.port, c.caDer, c.caSha256, token, tunnelPort)

        /** Why a connection failed, in the words the computers' cards use. */
        fun failureOf(e: IOException): Failure {
            // OkHttp tries each address of a name in turn and reports the first failure, the
            // others suppressed: a certificate refused on any of them is the answer.
            val all = generateSequence(listOf<Throwable>(e)) { level ->
                level.flatMap { listOfNotNull(it.cause) + it.suppressed }.takeIf { it.isNotEmpty() }
            }.take(4).flatten().toList()
            if (all.any { it is SSLException || it is java.security.cert.CertificateException }) return Failure.UNTRUSTED
            return firstFailure(e)
        }

        private fun firstFailure(e: IOException): Failure = when (e) {
            is SSLException -> Failure.UNTRUSTED
            is ConnectException -> if (e.message?.contains("refused", true) == true) Failure.REFUSED else Failure.UNREACHABLE
            is SocketTimeoutException, is NoRouteToHostException, is UnknownHostException -> Failure.UNREACHABLE
            else -> if (e.cause is java.security.cert.CertificateException) Failure.UNTRUSTED else Failure.UNREACHABLE
        }
    }
}
