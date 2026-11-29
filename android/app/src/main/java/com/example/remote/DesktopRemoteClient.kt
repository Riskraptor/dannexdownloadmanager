package com.example.remote

import com.example.data.PairedComputerEntity
import java.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

sealed interface RemoteResult<out T> {
    data class Success<T>(val data: T) : RemoteResult<T>
    data class WrongCode(val attemptsLeft: Int) : RemoteResult<Nothing>
    data object NoCode : RemoteResult<Nothing>
    data object TooSoon : RemoteResult<Nothing>
    data object NotPaired : RemoteResult<Nothing>
    data object BusyNoAnswer : RemoteResult<Nothing>
    data object CaMismatch : RemoteResult<Nothing>
    data object PayloadTooLarge : RemoteResult<Nothing>
    data class HttpError(val code: Int, val message: String) : RemoteResult<Nothing>
    data class NetworkError(val message: String) : RemoteResult<Nothing>
}

data class FetchedAuthority(
    val derBytes: ByteArray,
    val sha256Hex: String
)

/**
 * HTTPS client for DDM desktop remote control (`crates/remote`).
 * Never sends an `Origin` header, pins strictly to each computer's CA certificate,
 * and attaches `Authorization: Bearer <token>` on authenticated endpoints.
 */
class DesktopRemoteClient(
    private val tokenVault: TokenVault
) {
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = false
        explicitNulls = false
    }

    private val clientCache = ConcurrentHashMap<String, OkHttpClient>()

    suspend fun fetchCaCertificate(baseUrl: String): RemoteResult<FetchedAuthority> =
        withContext(Dispatchers.IO) {
            val client = TrustFactory.createBootstrapCaClient()
            val request = Request.Builder()
                .url("${baseUrl.trimEnd('/')}/ca.crt")
                .get()
                .build()
            try {
                client.newCall(request).execute().use { resp ->
                    if (!resp.isSuccessful) {
                        return@withContext RemoteResult.HttpError(resp.code, resp.message)
                    }
                    val bytes = resp.body?.bytes()
                        ?: return@withContext RemoteResult.NetworkError("Empty CA response")
                    if (bytes.isEmpty()) {
                        return@withContext RemoteResult.NetworkError("Empty CA certificate")
                    }
                    RemoteResult.Success(
                        FetchedAuthority(
                            derBytes = bytes,
                            sha256Hex = TrustFactory.sha256Hex(bytes)
                        )
                    )
                }
            } catch (e: IOException) {
                RemoteResult.NetworkError(e.message ?: "Connection failed")
            }
        }

    suspend fun pair(
        baseUrl: String,
        caDerBytes: ByteArray,
        code: String,
        phoneName: String
    ): RemoteResult<PairResponse> = withContext(Dispatchers.IO) {
        val client = TrustFactory.createPinnedClient(caDerBytes)
        val bodyJson = json.encodeToString(PairRequest.serializer(), PairRequest(code = code, name = phoneName))
        val request = Request.Builder()
            .url("${baseUrl.trimEnd('/')}/api/pair")
            .post(bodyJson.toRequestBody(JSON_MEDIA))
            .build()
        executeJson(client, request) { raw ->
            json.decodeFromString(PairResponse.serializer(), raw)
        }
    }

    suspend fun getList(computer: PairedComputerEntity): RemoteResult<ListAnswer> =
        withContext(Dispatchers.IO) {
            val request = authedBuilder(computer, "/api/list").get().build()
            executeJson(pinnedClientFor(computer), request) { raw ->
                json.decodeFromString(ListAnswer.serializer(), raw)
            }
        }

    suspend fun addUrl(
        computer: PairedComputerEntity,
        url: String,
        category: String? = null,
        queue: String? = null,
        start: Boolean = true
    ): RemoteResult<Unit> = withContext(Dispatchers.IO) {
        val payload = json.encodeToString(
            AddDownloadRequest.serializer(),
            AddDownloadRequest(url = url, category = category, queue = queue, start = start)
        )
        val request = authedBuilder(computer, "/api/add")
            .post(payload.toRequestBody(JSON_MEDIA))
            .build()
        executeUnit(pinnedClientFor(computer), request)
    }

    suspend fun uploadTorrent(
        computer: PairedComputerEntity,
        torrentBytes: ByteArray,
        category: String? = null,
        queue: String? = null,
        start: Boolean = true
    ): RemoteResult<Unit> = withContext(Dispatchers.IO) {
        if (torrentBytes.size > MAX_TORRENT_BYTES) {
            return@withContext RemoteResult.PayloadTooLarge
        }
        val params = buildList {
            if (!category.isNullOrBlank()) add("category=${java.net.URLEncoder.encode(category, "UTF-8")}")
            if (!queue.isNullOrBlank()) add("queue=${java.net.URLEncoder.encode(queue, "UTF-8")}")
            add("start=$start")
        }.joinToString("&")
        val path = if (params.isNotEmpty()) "/api/torrent?$params" else "/api/torrent"
        val request = authedBuilder(computer, path)
            .post(torrentBytes.toRequestBody(TORRENT_MEDIA))
            .build()
        executeUnit(pinnedClientFor(computer), request)
    }

    suspend fun act(
        computer: PairedComputerEntity,
        action: String,
        ids: List<String>
    ): RemoteResult<Unit> = withContext(Dispatchers.IO) {
        val payload = json.encodeToString(
            ActRequest.serializer(),
            ActRequest(action = action, ids = ids)
        )
        val request = authedBuilder(computer, "/api/act")
            .post(payload.toRequestBody(JSON_MEDIA))
            .build()
        executeUnit(pinnedClientFor(computer), request)
    }

    suspend fun controlQueue(
        computer: PairedComputerEntity,
        name: String,
        start: Boolean
    ): RemoteResult<Unit> = withContext(Dispatchers.IO) {
        val payload = json.encodeToString(
            QueueControlRequest.serializer(),
            QueueControlRequest(name = name, start = start)
        )
        val request = authedBuilder(computer, "/api/queue")
            .post(payload.toRequestBody(JSON_MEDIA))
            .build()
        executeUnit(pinnedClientFor(computer), request)
    }

    suspend fun share(
        computer: PairedComputerEntity,
        title: String? = null,
        text: String? = null,
        url: String? = null,
        quality: String? = null,
        category: String? = null,
        start: Boolean = true
    ): RemoteResult<ShareResponse> = withContext(Dispatchers.IO) {
        val payload = json.encodeToString(
            ShareRequest.serializer(),
            ShareRequest(
                title = title,
                text = text,
                url = url,
                quality = quality,
                category = category,
                start = start
            )
        )
        val request = authedBuilder(computer, "/api/share")
            .post(payload.toRequestBody(JSON_MEDIA))
            .build()
        executeJson(pinnedClientFor(computer), request) { raw ->
            if (raw.isBlank()) ShareResponse(video = false, ok = true)
            else json.decodeFromString(ShareResponse.serializer(), raw)
        }
    }

    suspend fun markSentDone(
        computer: PairedComputerEntity,
        sentId: String
    ): RemoteResult<Unit> = withContext(Dispatchers.IO) {
        val payload = json.encodeToString(SentDoneRequest.serializer(), SentDoneRequest(id = sentId))
        val request = authedBuilder(computer, "/api/sent/done")
            .post(payload.toRequestBody(JSON_MEDIA))
            .build()
        executeUnit(pinnedClientFor(computer), request)
    }

    suspend fun forget(computer: PairedComputerEntity): RemoteResult<Unit> =
        withContext(Dispatchers.IO) {
            val request = authedBuilder(computer, "/api/forget")
                .post(ByteArray(0).toRequestBody(null))
                .build()
            executeUnit(pinnedClientFor(computer), request)
        }

    suspend fun getTexts(
        computer: PairedComputerEntity,
        lang: String
    ): RemoteResult<Map<String, String>> = withContext(Dispatchers.IO) {
        val request = authedBuilder(computer, "/api/texts?lang=$lang").get().build()
        executeJson(pinnedClientFor(computer), request) { raw ->
            json.decodeFromString<Map<String, String>>(raw)
        }
    }

    fun pinnedClientFor(computer: PairedComputerEntity): OkHttpClient {
        return clientCache.getOrPut(computer.caSha256) {
            val caDer = Base64.getDecoder().decode(computer.caCertBase64)
            TrustFactory.createPinnedClient(caDer)
        }
    }

    fun bearerTokenFor(computer: PairedComputerEntity): String {
        return tokenVault.decrypt(computer.encryptedTokenBase64, computer.tokenIvBase64)
    }

    fun baseUrlFor(computer: PairedComputerEntity): String {
        return if (computer.host.contains(':') && !computer.host.startsWith('[')) {
            "https://[${computer.host}]:${computer.port}"
        } else {
            "https://${computer.host}:${computer.port}"
        }
    }

    private fun authedBuilder(computer: PairedComputerEntity, path: String): Request.Builder {
        val token = bearerTokenFor(computer)
        val url = "${baseUrlFor(computer)}$path"
        return Request.Builder()
            .url(url)
            .header("Authorization", "Bearer $token")
    }

    private inline fun <T> executeJson(
        client: OkHttpClient,
        request: Request,
        decode: (String) -> T
    ): RemoteResult<T> {
        return try {
            client.newCall(request).execute().use { resp ->
                val raw = resp.body?.string().orEmpty()
                if (resp.isSuccessful) {
                    RemoteResult.Success(decode(raw))
                } else {
                    mapErrorResponse(resp.code, resp.message, raw)
                }
            }
        } catch (e: Exception) {
            RemoteResult.NetworkError(e.message ?: "Network error")
        }
    }

    private fun executeUnit(client: OkHttpClient, request: Request): RemoteResult<Unit> {
        return try {
            client.newCall(request).execute().use { resp ->
                if (resp.isSuccessful) {
                    RemoteResult.Success(Unit)
                } else {
                    val raw = resp.body?.string().orEmpty()
                    mapErrorResponse(resp.code, resp.message, raw)
                }
            }
        } catch (e: Exception) {
            RemoteResult.NetworkError(e.message ?: "Network error")
        }
    }

    private fun mapErrorResponse(statusCode: Int, statusMsg: String, rawBody: String): RemoteResult<Nothing> {
        val parsed = runCatching { json.decodeFromString(ApiErrorBody.serializer(), rawBody) }.getOrNull()
        return when (parsed?.code) {
            "wrong-code" -> RemoteResult.WrongCode(parsed.left ?: 0)
            "no-code" -> RemoteResult.NoCode
            "too-soon" -> RemoteResult.TooSoon
            "not-paired" -> RemoteResult.NotPaired
            "no-answer" -> RemoteResult.BusyNoAnswer
            else -> when (statusCode) {
                401 -> RemoteResult.NotPaired
                410 -> RemoteResult.NoCode
                429 -> RemoteResult.TooSoon
                503 -> RemoteResult.BusyNoAnswer
                else -> RemoteResult.HttpError(
                    code = statusCode,
                    message = parsed?.error?.takeIf { it.isNotBlank() } ?: statusMsg
                )
            }
        }
    }

    companion object {
        private val JSON_MEDIA = "application/json; charset=utf-8".toMediaType()
        private val TORRENT_MEDIA = "application/x-bittorrent".toMediaType()
        const val MAX_TORRENT_BYTES = 10 * 1024 * 1024
    }
}
