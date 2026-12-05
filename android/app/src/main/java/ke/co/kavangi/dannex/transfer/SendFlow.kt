package ke.co.kavangi.dannex.transfer

import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.remote.RemoteResult
import ke.co.kavangi.dannex.remote.Target
import ke.co.kavangi.dannex.remote.UploadStart
import ke.co.kavangi.dannex.remote.UploadStatus
import ke.co.kavangi.dannex.remote.uploadPiece
import ke.co.kavangi.dannex.remote.uploadStart
import ke.co.kavangi.dannex.remote.uploadStatus
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.DigestOutputStream
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicLong

/** A file's SHA-256, read once: while it is copied, or in one pass before it goes. */
object Checksums {
    private const val BUFFER = 256 * 1024

    fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    /** The SHA-256 of what [input] holds (read to its end), [read] told each chunk's size. */
    fun sha256(input: InputStream, read: (Long) -> Unit = {}): String {
        val md = MessageDigest.getInstance("SHA-256")
        val buf = ByteArray(BUFFER)
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            md.update(buf, 0, n)
            read(n.toLong())
        }
        return hex(md.digest())
    }

    /** Copy [input] to [output], its SHA-256 taken on the way (no second pass over the copy). */
    fun copy(input: InputStream, output: OutputStream): String {
        val md = MessageDigest.getInstance("SHA-256")
        DigestOutputStream(output, md).use { input.copyTo(it, BUFFER) }
        return hex(md.digest())
    }
}

/**
 * One send's way to its computer, Android-free (the fake DDM tests it): its checksum read once
 * if it has none yet, posted (`503 waiting-for-ok`: the person there is asked first;
 * `403 refused`: they said no), then only the parts the computer lacks, in [PIECE]s. A file that
 * came whole but damaged (`422 checksum-mismatch`) is sent again from the start once, then it
 * stops and says so. Each change to the send is handed to [save] (the database and the caller's
 * copy). [run] answers null when the file is complete on the computer, else why it stopped.
 */
class SendFlow(
    private val client: RemoteClient,
    /** The computer as it is reached now (home network or the tunnel; it may change meanwhile). */
    private val target: () -> Target?,
    /** The file, read from its start. */
    private val open: (UploadEntity) -> InputStream?,
    private val save: suspend (UploadEntity) -> Unit,
    /** The computer took the file up (its notification, once a send). */
    private val started: (UploadEntity) -> Unit = {},
) {
    /** What the computer has of the file now, as it goes (for the speed and the bar); -1 before
     *  the parts go. */
    val sent = AtomicLong(-1)

    /** Bytes read for the checksum while it is taken, else -1. */
    val checked = AtomicLong(-1)

    private sealed interface Pass {
        data class Complete(val status: UploadStatus?) : Pass
        data object AllSent : Pass
        data class Failed(val failure: Failure) : Pass
    }

    suspend fun run(start: UploadEntity): Failure? {
        val t = target() ?: return Failure.NOT_PAIRED
        var u = start
        if (u.sha256 == null) {
            checked.set(0)
            val hash = try {
                open(u)?.use { Checksums.sha256(it) { n -> checked.addAndGet(n) } }
            } catch (_: IOException) {
                null
            } catch (_: SecurityException) {
                null
            } finally {
                checked.set(-1)
            }
            hash ?: return Failure.OTHER
            u = u.copy(sha256 = hash)
            save(u)
        }
        val body = UploadStart(
            u.name, u.size, u.mime, folder = u.folder,
            batch = u.batch, batchFiles = u.batchFiles.takeIf { u.batch != null && it > 0 },
            sha256 = u.sha256,
        )
        val first = when (val r = client.uploadStart(t, body)) {
            is RemoteResult.Ok -> r.value
            is RemoteResult.Err -> {
                val error = when (r.failure) {
                    // Not enough room there: how much is needed and free, for the row to say.
                    Failure.NO_SPACE -> r.code?.takeIf { it.startsWith("no-space:") }?.let { "NO_SPACE:" + it.removePrefix("no-space:") }
                    // Asked about first: the row says it waits for a yes (until the answer comes).
                    Failure.WAITING_FOR_OK -> WAITING_FOR_OK
                    else -> null
                }
                if (error != null && error != u.error) {
                    u = u.copy(error = error)
                    save(u)
                }
                return r.failure
            }
        }
        // Taken up: whatever it waited for is over.
        if (u.remoteId != first.id || u.error != null) {
            u = u.copy(remoteId = first.id, error = null)
            save(u)
        }
        if (first.complete) {
            u = u.copy(savedIn = first.savedIn ?: u.savedIn)
            save(u)
            return null
        }
        started(u)
        var status = first
        while (true) {
            when (val pass = sendMissing(u, status, t) { u = it }) {
                is Pass.Complete -> {
                    u = u.copy(savedIn = pass.status?.savedIn ?: u.savedIn)
                    save(u)
                    return null
                }
                Pass.AllSent -> break
                is Pass.Failed -> {
                    if (pass.failure != Failure.DAMAGED) return pass.failure
                    // It came whole but not the same: the computer dropped what came. Sent again
                    // from the start once; damaged again, it stops and says so.
                    u = u.copy(damaged = u.damaged + 1, sent = 0)
                    save(u)
                    if (u.damaged > 1) return Failure.DAMAGED
                    status = when (val r = client.uploadStatus(target() ?: t, first.id)) {
                        is RemoteResult.Ok -> r.value
                        is RemoteResult.Err -> return r.failure
                    }
                    if (status.complete) {
                        u = u.copy(savedIn = status.savedIn ?: u.savedIn)
                        save(u)
                        return null
                    }
                }
            }
        }
        // Every part sent: the computer says whether it is whole (a part cut short is sent again next time).
        return when (val r = client.uploadStatus(target() ?: t, first.id)) {
            is RemoteResult.Ok -> if (r.value.complete) {
                u = u.copy(savedIn = r.value.savedIn ?: u.savedIn)
                save(u)
                null
            } else {
                Failure.OTHER
            }
            is RemoteResult.Err -> r.failure
        }
    }

    /** The parts [status] lacks, read once forwards from the file's start. */
    private suspend fun sendMissing(start: UploadEntity, status: UploadStatus, t: Target, keep: (UploadEntity) -> Unit): Pass {
        var u = start
        val total = if (u.size >= 0) u.size else status.size
        val missing = status.missing()
        sent.set(total - missing.sumOf { it.last - it.first + 1 })
        val input = runCatching { open(u) }.getOrNull() ?: return Pass.Failed(Failure.OTHER)
        input.use { stream ->
            var at = 0L
            for (gap in missing) {
                // Skip what the computer already has.
                while (at < gap.first) {
                    val n = runCatching { stream.skip(gap.first - at) }.getOrDefault(0)
                    if (n <= 0) return Pass.Failed(Failure.OTHER)
                    at += n
                }
                var from = gap.first
                while (from <= gap.last) {
                    val length = minOf(PIECE, gap.last - from + 1)
                    val r = client.uploadPiece(target() ?: t, status.id, from, length, total, stream) { n -> sent.addAndGet(n) }
                    at = from + length
                    if (r is RemoteResult.Err) {
                        u = u.copy(sent = sent.get())
                        keep(u)
                        save(u)
                        return Pass.Failed(r.failure)
                    }
                    from += length
                    val answer = (r as RemoteResult.Ok).value
                    u = u.copy(sent = sent.get(), savedIn = answer?.savedIn ?: u.savedIn)
                    keep(u)
                    save(u)
                    if (answer?.complete == true) return Pass.Complete(answer)
                }
            }
        }
        return Pass.AllSent
    }

    companion object {
        /** A piece sent in one request: small enough to lose little when the network drops. */
        const val PIECE = 4L shl 20

        /** [UploadEntity.error] while the person at the computer is asked whether to take it. */
        const val WAITING_FOR_OK = "WAITING_FOR_OK"

        /** [UploadEntity.error] once they said yes, until it goes (another file may be going there). */
        const val SAID_YES = "SAID_YES"
    }
}
