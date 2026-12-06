package ke.co.kavangi.dannex.remote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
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
data class UploadStart(
    val name: String,
    val size: Long,
    val mime: String,
    /** A folder sent as a folder: the one this file is in, relative, starting with the folder's
     *  name (`Trip/Day 1`); kept so on the computer. */
    val folder: String? = null,
    /** This phone's own id for files sent together, and how many they are ("3 of 12"). */
    val batch: String? = null,
    @SerialName("batch_files") val batchFiles: Int? = null,
    /** The file's SHA-256 (lowercase hex): the computer checks the whole file against it. */
    val sha256: String? = null,
)

/**
 * An upload as the computer has it (`UploadStatus`): the parts it holds, whether it is whole and
 * in place, and then the name of the folder it went to (never a path).
 */
data class UploadStatus(
    val id: String,
    val size: Long,
    val have: List<LongRange>,
    val complete: Boolean,
    val savedIn: String?,
    /** Once complete: the file's SHA-256 as the computer read it back from its disk. */
    val sha256: String? = null,
) {
    /** What is still missing, in order. */
    fun missing(): List<LongRange> = Uploading.missing(have, size)
}

/** `event: upload-answer`: the person at the computer said whether to take a file (`ok`). */
data class UploadAnswer(val name: String, val size: Long, val ok: Boolean)

/** One Server-Sent Event: its name (`event:`) and its data (the `data:` lines, joined). */
data class ServerEvent(val name: String, val data: String = "")

/** Not enough room on the computer: `507 {"why":"no-space","need","free"}`. */
data class NoSpace(val need: Long, val free: Long)

/**
 * One thing the computer sent this phone: a file to save, or a link to download here; [folder]
 * the folder it is in when a folder was sent as a folder (`Photos/2024`), kept so on the phone.
 */
data class OutboxItem(
    val id: String,
    val name: String,
    val size: Long,
    val mime: String?,
    val kind: String,
    val url: String?,
    val folder: String? = null,
) {
    val isLink get() = kind == "link"
}

private fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull
private fun JsonObject.n(k: String) = (this[k] as? JsonPrimitive)?.let { it.longOrNull ?: it.contentOrNull?.toLongOrNull() }

object Uploading {
    /** `have`'s "a-b,c-d" (inclusive) as ranges, sorted; empty: nothing yet. */
    fun ranges(have: String?): List<LongRange> = have.orEmpty().split(',').mapNotNull { part ->
        val p = part.trim()
        val a = p.substringBefore('-').toLongOrNull() ?: return@mapNotNull null
        val b = p.substringAfter('-', "").toLongOrNull() ?: return@mapNotNull null
        if (b >= a) a..b else null
    }.sortedBy { it.first }

    /** The parts of a file of [size] bytes not in [have]. */
    fun missing(have: List<LongRange>, size: Long): List<LongRange> {
        val out = mutableListOf<LongRange>()
        var at = 0L
        for (r in have.sortedBy { it.first }) {
            if (r.first > at) out += at until minOf(r.first, size)
            at = maxOf(at, r.last + 1)
        }
        if (at < size) out += at until size
        return out.filter { !it.isEmpty() }
    }

    fun status(o: JsonObject?): UploadStatus? {
        o ?: return null
        val id = o.s("id") ?: return null
        return UploadStatus(
            id = id,
            size = o.n("size") ?: -1,
            have = ranges(o.s("have")),
            complete = (o["complete"] as? JsonPrimitive)?.contentOrNull == "true",
            savedIn = o.s("saved_in"),
            sha256 = o.s("sha256"),
        )
    }

    /** An `upload-answer` event's data, or null when it isn't one. */
    fun answer(data: String): UploadAnswer? {
        val o = runCatching { RemoteJson.parseToJsonElement(data) as? JsonObject }.getOrNull() ?: return null
        val name = o.s("name") ?: return null
        val ok = (o["ok"] as? JsonPrimitive)?.contentOrNull ?: return null
        return UploadAnswer(name, o.n("size") ?: -1, ok == "true")
    }

    fun noSpace(o: JsonObject?): NoSpace? = o?.takeIf { it.s("why") == "no-space" }?.let { NoSpace(it.n("need") ?: 0, it.n("free") ?: 0) }
}

/**
 * Start an upload, or find it again: the same file posted again takes up where it was. A `507`
 * carries how much room is needed and free ([RemoteResult.Err.code] `no-space:<need>:<free>`);
 * `503 waiting-for-ok` ([Failure.WAITING_FOR_OK]): the person at the computer is asked first,
 * post again later (or at once on `event: upload-answer`); `403 refused` ([Failure.SAID_NO]).
 */
suspend fun RemoteClient.uploadStart(t: Target, name: String, size: Long, mime: String): RemoteResult<UploadStatus> =
    uploadStart(t, UploadStart(name, size, mime))

suspend fun RemoteClient.uploadStart(t: Target, start: UploadStart): RemoteResult<UploadStatus> =
    withContext(Dispatchers.IO) {
        val req = authorized(t, "${t.baseUrl}/api/upload").post(jsonBody(UploadStart.serializer(), start)).build()
        try {
            clientFor(t).newCall(req).execute().use { res -> statusOf(res.code, res.isSuccessful, res.body.string()) }
        } catch (e: IOException) {
            RemoteResult.Err(RemoteClient.failureOf(e))
        }
    }

/** What the computer has of upload [id] now. */
suspend fun RemoteClient.uploadStatus(t: Target, id: String): RemoteResult<UploadStatus> =
    when (val r = call(t, "/api/upload/$id", null, JsonElement.serializer(), "GET")) {
        is RemoteResult.Ok -> Uploading.status(r.value as? JsonObject)?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
        is RemoteResult.Err -> r
    }

private fun statusOf(code: Int, ok: Boolean, text: String): RemoteResult<UploadStatus> {
    val o = runCatching { RemoteJson.parseToJsonElement(text) as? JsonObject }.getOrNull()
    if (ok) return Uploading.status(o)?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
    Uploading.noSpace(o)?.let { return RemoteResult.Err(Failure.NO_SPACE, "no-space:${it.need}:${it.free}", status = code) }
    val why = o?.s("code") ?: o?.s("why")
    return RemoteResult.Err(failureOf(why, code), why, status = code)
}

/**
 * Send bytes [from]..[from]+[length]-1 of upload [id] (of [total] bytes) read from [input],
 * reporting each chunk written to [progress]. The computer answers what it has now (the last
 * piece: `complete`, and the folder it went to).
 */
suspend fun RemoteClient.uploadPiece(
    t: Target,
    id: String,
    from: Long,
    length: Long,
    total: Long,
    input: InputStream,
    progress: (Long) -> Unit,
): RemoteResult<UploadStatus?> = withContext(Dispatchers.IO) {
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
            if (res.isSuccessful && text.isBlank()) return@withContext RemoteResult.Ok(null)
            statusOf(res.code, res.isSuccessful, text)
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
                    OutboxItem(id, o.s("name") ?: id, o.n("size") ?: -1, o.s("mime"), o.s("kind") ?: "file", o.s("url"), o.s("folder")?.takeIf { it.isNotBlank() })
                },
            )
        }
        is RemoteResult.Err -> r
    }

/** Saved (or dismissed): the computer stops offering it. */
suspend fun RemoteClient.outboxAck(t: Target, id: String) = call<Unit>(t, "/api/outbox/$id", null, null, "DELETE")

/**
 * The computer's events, as they come (`event:` names: `outbox`, `list`, `upload`,
 * `upload-answer`, `ping`, with their data): the flow ends when the connection does (the caller
 * connects again after a wait).
 */
fun RemoteClient.events(t: Target): Flow<ServerEvent> = callbackFlow {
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
                val data = StringBuilder()
                var any = false
                while (true) {
                    val line = source.readUtf8Line() ?: break
                    when {
                        line.startsWith("event:") -> {
                            name = line.substringAfter(':').trim()
                            any = true
                        }
                        line.startsWith("data:") -> {
                            if (data.isNotEmpty()) data.append('\n')
                            data.append(line.substringAfter(':').removePrefix(" "))
                            any = true
                        }
                        // A blank line ends an event; comments (`:`) and stray blank lines send nothing.
                        line.isEmpty() && any -> {
                            trySend(ServerEvent(name, data.toString()))
                            name = "message"
                            data.setLength(0)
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
