package ke.co.kavangi.dannex.video

import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.io.IOException

private val json = Json { ignoreUnknownKeys = true; encodeDefaults = false }

/**
 * What a person asked a video to be saved as, kept in its download's row (`media`): enough to
 * find its addresses again by itself when a site's have run out, days later or after a restart.
 */
@Serializable
data class Wanted(
    /** [VIDEO] or [SOUND]. */
    val kind: String = VIDEO,
    /** 1080 for 1080p, or the nearest below it; 0: the best there is. */
    val lines: Int = 0,
    val hdr: Boolean = false,
    /** The file it becomes (`mp4`, `webm`, `m4a`, `opus`…); empty: what suits it. */
    val ext: String = "",
    /** The site's own names of the streams chosen. */
    val main: String? = null,
    val sound: String? = null,
    /** The sound's language; null: the original's. */
    val language: String? = null,
    /** Subtitles saved beside it ([PageSubtitle.key]). */
    val subtitles: List<String> = emptyList(),
    /** Only a part of it, in ms; [to] 0: to the end. */
    val from: Long = 0,
    val to: Long = 0,
    /** Its place in a post of several videos, from 1. */
    val item: Int = 0,
    /** The download's address is a stream's or a file's own, found in a page ([PageMedia.Kind]'s name): no page is read for it. */
    val found: String? = null,
    /** What the page sent with its own request for it. */
    val headers: Map<String, String> = emptyMap(),
    /** A live broadcast recorded until it ends or is stopped. */
    val live: Boolean = false,
    /** Recording it was asked to stop: what came is put together, nothing more is fetched. */
    val stopped: Boolean = false,
    /** Its size when it was chosen; a guess when [about]. */
    val size: Long = 0,
    val about: Boolean = true,
    /** The person's sign-in for the site goes with the look-up. */
    val signedIn: Boolean = false,
    /** From a private tab: nothing about it is remembered. */
    val privately: Boolean = false,
) {
    val part get() = from > 0 || to > 0

    fun encode(): String = json.encodeToString(this)

    companion object {
        const val VIDEO = "video"
        const val SOUND = "sound"

        fun of(media: String?): Wanted? = media?.let { runCatching { json.decodeFromString<Wanted>(it) }.getOrNull() }
    }
}

/** A stream with its addresses of the moment, and what they are asked with. */
@Serializable
data class Source(
    /** [FILE]: one file asked for in parts; [PIECES]: many small files in order; [LIST]: a playlist still to be read. */
    val way: String,
    val url: String,
    val headers: Map<String, String> = emptyMap(),
    val cookies: String? = null,
    /** Picture, sound or both, by what the site says ([BOTH] when it doesn't). */
    val role: String = BOTH,
    val id: String = "",
    val size: Long = 0,
    val about: Boolean = true,
    val chunk: Long = 0,
    val list: PieceList? = null,
    val lines: Int = 0,
    val codec: String = "",
) {
    companion object {
        const val FILE = "file"
        const val PIECES = "pieces"
        const val LIST = "list"
        const val PICTURE = "picture"
        const val SOUND = "sound"
        const val BOTH = "both"
    }
}

@Serializable
data class SubtitleSource(val key: String, val code: String, val ext: String, val url: String, val headers: Map<String, String> = emptyMap(), val cookies: String? = null)

/** How a video is put together: its streams and their addresses, kept in its work folder only. */
@Serializable
data class Plan(
    val sources: List<Source>,
    /** `mp4`, `webm`, `m4a`, `opus`, or the file's own ending when it is saved [whole]. */
    val ext: String,
    val whole: Boolean = false,
    val title: String = "",
    val seconds: Double = 0.0,
    val subtitles: List<SubtitleSource> = emptyList(),
    val at: Long = 0,
    /** It is being broadcast now. */
    val live: Boolean = false,
) {
    val size: Long get() = if (sources.any { it.size <= 0 }) 0 else sources.sumOf { it.size }
}

/** How far one file of a plan came, so that a stop, a crash or a reboot resumes exactly. */
@Serializable
data class Kept(
    val size: Long = -1,
    val done: Long = 0,
    val segments: String = "[]",
    val validator: String? = null,
    val resumable: Boolean = false,
    val mime: String? = null,
    val finished: Boolean = false,
)

/**
 * A video's own folder while it is being saved: its plan, the streams as far as they came, its
 * pieces. Gone when it is done or removed.
 */
class Work(val dir: File) {
    init {
        dir.mkdirs()
    }

    private fun read(name: String): String? = runCatching { File(dir, name).takeIf { it.isFile && it.length() < 64_000_000 }?.readText() }.getOrNull()

    /** Written beside and renamed: a stop in the middle leaves the old one. */
    private fun write(name: String, text: String) {
        dir.mkdirs()
        val tmp = File(dir, "$name.tmp")
        tmp.writeText(text)
        val to = File(dir, name)
        if (!tmp.renameTo(to)) {
            to.delete()
            if (!tmp.renameTo(to)) throw IOException("the work folder takes no file")
        }
    }

    var plan: Plan?
        get() = read("plan.json")?.let { runCatching { json.decodeFromString<Plan>(it) }.getOrNull() }
        set(v) = if (v == null) {
            File(dir, "plan.json").delete()
            Unit
        } else {
            write("plan.json", json.encodeToString(v))
        }

    fun kept(i: Int): Kept = read("s$i.json")?.let { runCatching { json.decodeFromString<Kept>(it) }.getOrNull() } ?: Kept()

    fun keep(i: Int, k: Kept) = write("s$i.json", json.encodeToString(k))

    fun list(i: Int): PieceList? = read("l$i.json")?.let { runCatching { json.decodeFromString<PieceList>(it) }.getOrNull() }

    fun keepList(i: Int, l: PieceList) = write("l$i.json", json.encodeToString(l))

    /** Stream [i]'s file, once whole. */
    fun file(i: Int) = File(dir, "s$i")

    /** Where stream [i]'s pieces are. */
    fun pieces(i: Int) = File(dir, "p$i").apply { mkdirs() }

    /** What came of stream [i] goes: another one is in its place. */
    fun drop(i: Int) {
        listOf("s$i.json", "s$i", "s$i$PART", "l$i.json", "o$i.json").forEach { File(dir, it).delete() }
        File(dir, "p$i").deleteRecursively()
    }

    /** Stream [i] has new addresses: its list is read again, and its pieces stay if it is the same one. */
    fun renew(i: Int) {
        val now = File(dir, "l$i.json")
        if (now.exists()) {
            File(dir, "o$i.json").delete()
            now.renameTo(File(dir, "o$i.json"))
        }
    }

    /** Stream [i]'s list as it was before its addresses were new. */
    fun before(i: Int): PieceList? = read("o$i.json")?.let { runCatching { json.decodeFromString<PieceList>(it) }.getOrNull() }

    /** Subtitles fetched and waiting for their video. */
    fun subtitles(code: String) = File(dir, "t-${code.filter { it.isLetterOrDigit() || it == '-' }}.srt")

    /** Everything fetched goes, the plan stays. */
    fun dropStreams() {
        dir.listFiles()?.filter { it.name != "plan.json" }?.forEach { it.deleteRecursively() }
    }

    /** Bytes of it on the phone. */
    fun size(): Long = dir.walkBottomUp().filter { it.isFile }.sumOf { it.length() }

    fun delete() {
        dir.deleteRecursively()
    }

    companion object {
        /** As every unfinished file of DDM's is named. */
        const val PART = ".ddm.part"
    }
}

/** Where the videos being saved have their folders: DDM's own storage, seen by no other app. */
class Works(private val root: File) {
    fun of(id: Long) = Work(File(root, id.toString()))

    fun has(id: Long) = File(root, id.toString()).isDirectory

    fun drop(id: Long) {
        File(root, id.toString()).deleteRecursively()
    }

    /** Folders whose download is gone (removed while the app was closed). */
    fun sweep(alive: Set<Long>) {
        root.listFiles()?.filter { it.name.toLongOrNull()?.let { id -> id !in alive } ?: true }?.forEach { it.deleteRecursively() }
    }

    val room: Long get() = runCatching {
        root.mkdirs()
        root.usableSpace
    }.getOrDefault(-1)
}
