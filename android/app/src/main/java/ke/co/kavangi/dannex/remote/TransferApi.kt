package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import okhttp3.MediaType.Companion.toMediaTypeOrNull
import okhttp3.RequestBody
import okio.BufferedSink
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.TimeUnit

/**
 * Files both ways with a paired computer (android/HANDOFF.md): the phone's uploads, resumable
 * (`POST /api/upload`, `PUT /api/upload/{id}` in `Content-Range` pieces, `GET` what it has,
 * `DELETE` to cancel); the computer's outbox for this phone (`GET /api/outbox`, each file
 * streamed with Range from `/api/outbox/{id}`, `DELETE` once saved); and its events
 * (`GET /api/events`, Server-Sent Events) so the phone hears of them at once.
 */
@Serializable
data class UploadStart(val name: String, val size: Long, val mime: String)

/** One thing the computer sent this phone: a file to save, or a link to download here. */
data class OutboxItem(val id: String, val name: String, val size: Long, val mime: String?, val kind: String, val url: String?) {
    val isLink get() = kind == "link"
}

private fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull
private fun JsonObject.n(k: String) = (this[k] as? JsonPrimitive)?.let { it.longOrNull ?: it.contentOrNull?.toLongOrNull() }

/** Start an upload; its id on the computer. */
suspend fun RemoteClient.uploadStart(t: Target, name: String, size: Long, mime: String): RemoteResult<String> =
    when (val r = call(t, "/api/upload", jsonBody(UploadStart.serializer(), UploadStart(name, size, mime)), JsonElement.serializer())) {
        is RemoteResult.Ok -> (r.value as? JsonObject)?.s("id")?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
        is RemoteResult.Err -> r
    }

/** How many bytes of upload [id] the computer has (where to go on from). */
suspend fun RemoteClient.uploadHave(t: Target, id: String): RemoteResult<Long> =
    when (val r = call(t, "/api/upload/$id", null, JsonElement.serializer(), "GET")) {
        is RemoteResult.Ok -> {
            val o = r.value as? JsonObject
            val have = o?.n("have") ?: o?.n("received") ?: o?.n("bytes") ?: o?.n("size") ?: (r.value as? JsonPrimitive)?.longOrNull
            have?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
        }
        is RemoteResult.Err -> r
    }

/**
 * Send bytes [from]..[from]+[length]-1 of upload [id] (of [total] bytes) read from [input],
 * reporting each chunk written to [progress]. The computer answers what it has now; with the
 * last piece, where it saved the file (`saved`, or `path`/`folder`), when it says.
 */
suspend fun RemoteClient.uploadPiece(
    t: Target,
    id: String,
    from: Long,
    length: Long,
    total: Long,
    input: InputStream,
    progress: (Long) -> Unit,
): RemoteResult<String?> = withContext(Dispatchers.IO) {
    val body = object : RequestBody() {
        override fun contentType() = "application/octet-stream".toMediaTypeOrNull()
        override fun contentLength() = length
        override fun writeTo(sink: BufferedSink) {
            val buf = ByteArray(64 * 1024)
            var left = length
            while (left > 0) {
                val n = input.read(buf, 0, minOf(buf.size.toLong(), left).toInt())
                if (n < 0) throw IOException("the file ended early")
                sink.write(buf, 0, n)
                left -= n
                progress(n.toLong())
            }
        }
    }
    val req = authorized(t, "${t.baseUrl}/api/upload/$id")
        .header("Content-Range", "bytes $from-${from + length - 1}/$total")
        .put(body)
        .build()
    try {
        clientFor(t).newBuilder().writeTimeout(60, TimeUnit.SECONDS).build().newCall(req).execute().use { res ->
            val text = res.body.string()
            val o = runCatching { RemoteJson.parseToJsonElement(text) as? JsonObject }.getOrNull()
            if (res.isSuccessful) return@withContext RemoteResult.Ok(o?.let { it.s("saved") ?: it.s("path") ?: it.s("folder") })
            val code = o?.s("code") ?: o?.s("why")
            RemoteResult.Err(failureOf(code, res.code), code, status = res.code)
        }
    } catch (e: IOException) {
        RemoteResult.Err(RemoteClient.failureOf(e))
    }
}

suspend fun RemoteClient.uploadCancel(t: Target, id: String) = call<Unit>(t, "/api/upload/$id", null, null, "DELETE")

/** What the computer has for this phone now. */
suspend fun RemoteClient.outbox(t: Target): RemoteResult<List<OutboxItem>> =
    when (val r = call(t, "/api/outbox", null, JsonElement.serializer(), "GET")) {
        is RemoteResult.Ok -> {
            val arr = (r.value as? JsonArray) ?: ((r.value as? JsonObject)?.let { it["items"] ?: it["outbox"] } as? JsonArray) ?: JsonArray(emptyList())
            RemoteResult.Ok(
                arr.mapNotNull { e ->
                    val o = e as? JsonObject ?: return@mapNotNull null
                    val id = o.s("id") ?: return@mapNotNull null
                    OutboxItem(id, o.s("name") ?: id, o.n("size") ?: -1, o.s("mime"), o.s("kind") ?: "file", o.s("url"))
                },
            )
        }
        is RemoteResult.Err -> r
    }

/** Saved (or dismissed): the computer stops offering it. */
suspend fun RemoteClient.outboxAck(t: Target, id: String) = call<Unit>(t, "/api/outbox/$id", null, null, "DELETE")

/**
 * The computer's events, as they come (`event:` names: `outbox`, `list`, `progress`, `ping`):
 * the flow ends when the connection does (the caller connects again after a wait).
 */
fun RemoteClient.events(t: Target): Flow<String> = callbackFlow {
    val client = clientFor(t).newBuilder().readTimeout(90, TimeUnit.SECONDS).build()
    val call = client.newCall(authorized(t, "${t.baseUrl}/api/events").header("Accept", "text/event-stream").build())
    val reader = Thread {
        try {
            call.execute().use { res ->
                if (!res.isSuccessful) {
                    close(IOException("events: HTTP ${res.code}"))
                    return@use
                }
                val source = res.body.source()
                var name = "message"
                var any = false
                while (true) {
                    val line = source.readUtf8Line() ?: break
                    when {
                        line.startsWith("event:") -> {
                            name = line.substringAfter(':').trim()
                            any = true
                        }
                        line.startsWith("data:") -> any = true
                        // A blank line ends an event; comments (`:`) and stray blank lines send nothing.
                        line.isEmpty() && any -> {
                            trySend(name)
                            name = "message"
                            any = false
                        }
                    }
                }
                close()
            }
        } catch (e: IOException) {
            close(e)
        }
    }.apply {
        name = "ddm-events"
        isDaemon = true
        start()
    }
    awaitClose {
        call.cancel()
        reader.interrupt()
    }
}.flowOn(Dispatchers.IO)
