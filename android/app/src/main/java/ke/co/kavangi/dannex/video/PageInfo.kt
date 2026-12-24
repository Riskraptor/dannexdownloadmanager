package ke.co.kavangi.dannex.video

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull

/** Whether a stream has a picture (or a sound), and which kind: told, told to be missing, or not told. */
sealed interface Codec {
    /** The stream has none. */
    data object None : Codec

    /** It may have one: the site doesn't say. */
    data object Unknown : Codec

    data class Named(val name: String) : Codec

    val family: Family
        get() = when (this) {
            None, Unknown -> Family.UNKNOWN
            is Named -> Family.of(name)
        }

    /** The kinds that decide what a file can be joined into and whether the phone plays it. */
    enum class Family(val label: String) {
        H264("H.264"), H265("H.265"), VP8("VP8"), VP9("VP9"), AV1("AV1"), DOLBY_VISION("Dolby Vision"), MPEG4("MPEG-4"),
        AAC("AAC"), OPUS("Opus"), VORBIS("Vorbis"), MP3("MP3"), AC3("Dolby Digital"), EAC3("Dolby Digital Plus"), DTS("DTS"), FLAC("FLAC"),
        UNKNOWN(""),
        ;

        companion object {
            fun of(codec: String): Family {
                val c = codec.trim().lowercase()
                return when {
                    c.startsWith("avc") || c == "h264" -> H264
                    c.startsWith("dvh") || c.startsWith("dva") -> DOLBY_VISION
                    c.startsWith("hev") || c.startsWith("hvc") || c == "h265" || c == "hevc" -> H265
                    c.startsWith("vp09") || c.startsWith("vp9") -> VP9
                    c.startsWith("vp08") || c.startsWith("vp8") -> VP8
                    c.startsWith("av01") || c == "av1" -> AV1
                    c.startsWith("mp4v") -> MPEG4
                    c == "mp4a.69" || c == "mp4a.6b" || c == "mp4a.40.34" || c == "mp3" -> MP3
                    c.startsWith("mp4a") || c == "aac" -> AAC
                    c.startsWith("opus") -> OPUS
                    c.startsWith("vorbis") -> VORBIS
                    c.startsWith("ec-3") || c.startsWith("eac3") || c.startsWith("ec3") -> EAC3
                    c.startsWith("ac-3") || c.startsWith("ac3") -> AC3
                    c.startsWith("dts") -> DTS
                    c.startsWith("flac") || c == "fla" -> FLAC
                    else -> UNKNOWN
                }
            }
        }
    }
}

/** A piece of a stream the page reader listed: its address and, when only a part of it, the bytes. */
data class Fragment(val url: String, val from: Long = -1, val to: Long = -1, val seconds: Double = 0.0)

/** One of the streams a site offers for a video, as the page reader says it. */
data class PageFormat(
    val id: String,
    val url: String,
    val ext: String? = null,
    val protocol: String = "https",
    val width: Int = 0,
    val height: Int = 0,
    val fps: Double = 0.0,
    val picture: Codec = Codec.Unknown,
    val sound: Codec = Codec.Unknown,
    /** Its size in bytes when the site says it; 0: not told. */
    val size: Long = 0,
    /** The site's own guess of its size. */
    val sizeGuess: Long = 0,
    /** Kilobits a second, picture and sound together. */
    val rate: Double = 0.0,
    val channels: Int = 0,
    val language: String? = null,
    /** How much the site prefers its language: the original's is the highest. */
    val languageRank: Int = 0,
    val hdr: Boolean = false,
    val protectedMedia: Boolean = false,
    val headers: Map<String, String> = emptyMap(),
    /** The cookies of the page reader's own visit this stream needs (a site's pass for its media). */
    val cookies: String? = null,
    val fragments: List<Fragment> = emptyList(),
    /** The most bytes the site likes to be asked for at once; 0: no such limit. */
    val chunk: Long = 0,
    val note: String? = null,
) {
    val hasPicture get() = picture != Codec.None
    val hasSound get() = sound != Codec.None

    /** A list of pieces (HLS), not a file. */
    val hls get() = protocol.contains("m3u8")
    val dash get() = protocol.contains("dash") && fragments.isNotEmpty()

    /** A whole file, asked for as any download. */
    val file get() = !hls && !dash && (protocol.startsWith("http") && !protocol.contains("dash"))

    /** The quality people call it by: the shorter side (a phone's upright 1080 × 1920 is 1080p too). */
    val lines: Int get() = if (width > 0 && height > 0) minOf(width, height) else height

    /** Its size for a video of [seconds]: told, guessed by the site, or worked out from its rate. */
    fun about(seconds: Double): Long = when {
        size > 0 -> size
        sizeGuess > 0 -> sizeGuess
        seconds > 0 && rate > 0 -> (seconds * rate * 125).toLong()
        else -> 0
    }
}

/** Subtitles a page has in one language, by the kinds of file they come in. */
data class PageSubtitle(
    val code: String,
    val name: String,
    /** Made by a machine from the sound, not written by a person. */
    val automatic: Boolean,
    val files: List<File>,
) {
    data class File(val ext: String, val url: String, val protocol: String = "https", val headers: Map<String, String> = emptyMap())

    /** How it is kept in a download: the code, marked when automatic. */
    val key get() = if (automatic) "auto:$code" else code
}

data class Chapter(val title: String, val from: Double, val to: Double)

/** A page's video, as the page reader found it. */
data class PageVideo(
    val id: String?,
    val title: String,
    val page: String,
    val site: String,
    val author: String? = null,
    val seconds: Double = 0.0,
    val picture: String? = null,
    val live: Boolean = false,
    /** A broadcast or premiere still to come. */
    val upcoming: Boolean = false,
    /** The stream or file it is, found in its page (the browser saw it); null: read from the page. */
    val found: PageMedia? = null,
    val language: String? = null,
    val formats: List<PageFormat> = emptyList(),
    val subtitles: List<PageSubtitle> = emptyList(),
    val chapters: List<Chapter> = emptyList(),
    /** Its place in a post of several, from 1; 0: the page's only one. */
    val item: Int = 0,
)

/** One entry of a playlist, a channel or an album. */
data class ListEntry(
    val index: Int,
    val url: String,
    val title: String,
    val seconds: Double = 0.0,
    val picture: String? = null,
    /** Private, deleted or for members: listed, not to be had. */
    val unavailable: Boolean = false,
    /** A list itself (a channel's Videos, Shorts, Live): opened, not downloaded. */
    val list: Boolean = false,
)

data class PageList(
    val title: String,
    val page: String,
    val site: String,
    val author: String? = null,
    /** How many it has, when the site says; -1: not told. */
    val total: Int = -1,
    val entries: List<ListEntry>,
)

/** What a page turned out to be. */
sealed interface PageAnswer {
    data class One(val video: PageVideo) : PageAnswer

    /** Several videos on one page (a post), each already read. */
    data class Several(val title: String, val page: String, val site: String, val videos: List<PageVideo>) : PageAnswer
    data class Many(val list: PageList) : PageAnswer
}

/**
 * The page reader's answer (one JSON document) read into [PageAnswer]. Nothing in it is trusted:
 * a field that isn't what it should be counts as not told.
 */
object PageReading {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    /** More formats than any site has: the rest are left. */
    private const val MAX_FORMATS = 600
    private const val MAX_FRAGMENTS = 60_000

    /** Titles a site gives the entries it won't show. */
    private val GONE = setOf("[Private video]", "[Deleted video]", "[Unavailable video]")

    fun read(text: String, asked: String): PageAnswer? {
        val o = runCatching { json.parseToJsonElement(text) }.getOrNull() as? JsonObject ?: return null
        if (o.str("_type") == "playlist" || (o["entries"] is JsonArray && o["formats"] == null)) return many(o, asked)
        return PageAnswer.One(video(o, asked, 0))
    }

    private fun many(o: JsonObject, asked: String): PageAnswer? {
        val entries = (o["entries"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }
        val page = o.str("webpage_url") ?: asked
        val site = siteOf(o, page)
        val title = o.str("title") ?: o.str("playlist_title") ?: site
        val read = entries.filter { it["formats"] is JsonArray || (it["url"] != null && it.str("_type").let { t -> t == null || t == "video" } && it["format_id"] != null) }
        if (read.isNotEmpty() && read.size == entries.size) {
            val videos = read.mapIndexed { i, e -> video(e, asked, if (read.size > 1) (e.int("playlist_index").takeIf { it > 0 } ?: (i + 1)) else 0) }
            return if (videos.size == 1) PageAnswer.One(videos[0]) else PageAnswer.Several(title, page, site, videos)
        }
        val list = entries.mapIndexedNotNull { i, e -> entry(e, i + 1) }
        return PageAnswer.Many(PageList(title, page, site, o.str("channel") ?: o.str("uploader"), o.int("playlist_count", -1), list))
    }

    private fun entry(o: JsonObject, at: Int): ListEntry? {
        val url = listOfNotNull(o.str("webpage_url"), o.str("url")).firstOrNull { it.startsWith("http://") || it.startsWith("https://") } ?: return null
        val title = o.str("title")?.trim()?.takeIf { it.isNotEmpty() } ?: o.str("id") ?: url
        val list = o.str("_type") == "playlist" || (o.str("ie_key") ?: "").let { it.endsWith("Tab") || it.endsWith("Playlist") || it.endsWith("Set") || it.endsWith("Album") }
        return ListEntry(
            index = o.int("playlist_index").takeIf { it > 0 } ?: at, url = url, title = title, seconds = o.num("duration").coerceAtLeast(0.0),
            picture = picture(o), list = list,
            unavailable = title in GONE || o.str("availability") in setOf("private", "premium_only", "subscriber_only", "needs_auth"),
        )
    }

    private fun video(o: JsonObject, asked: String, item: Int): PageVideo {
        val page = o.str("webpage_url") ?: o.str("original_url") ?: asked
        val listed = (o["formats"] as? JsonArray)?.take(MAX_FORMATS)?.mapNotNull { (it as? JsonObject)?.let(::format) }
        // A page with one file only says it on the video itself.
        val formats = if (listed.isNullOrEmpty()) listOfNotNull(format(o)) else listed
        val status = o.str("live_status")
        return PageVideo(
            id = o.str("id"), title = o.str("title")?.trim()?.takeIf { it.isNotEmpty() } ?: o.str("id") ?: siteOf(o, page), page = page,
            site = siteOf(o, page), author = o.str("channel") ?: o.str("uploader") ?: o.str("artist") ?: o.str("creator"),
            seconds = o.num("duration").coerceAtLeast(0.0), picture = picture(o),
            live = o.bool("is_live") == true || status == "is_live", upcoming = status == "is_upcoming",
            language = o.str("language"), formats = formats, subtitles = subtitles(o), chapters = chapters(o), item = item,
        )
    }

    private fun format(o: JsonObject): PageFormat? {
        val url = o.str("url")?.takeIf { it.startsWith("http://") || it.startsWith("https://") } ?: return null
        val ext = o.str("ext")
        // Storyboards (sheets of small pictures) are no video.
        if (ext == "mhtml" || o.str("protocol") == "mhtml") return null
        val headers = (o["http_headers"] as? JsonObject)?.mapNotNull { (k, v) -> (v as? JsonPrimitive)?.contentOrNull?.let { k to it } }?.toMap().orEmpty()
        val range = o.str("dynamic_range")
        return PageFormat(
            id = o.str("format_id") ?: "0", url = url, ext = ext, protocol = o.str("protocol") ?: url.substringBefore(':'),
            width = o.int("width"), height = o.int("height"), fps = o.num("fps").coerceAtLeast(0.0), picture = codec(o, "vcodec", "video_ext"),
            sound = codec(o, "acodec", "audio_ext"), size = o.num("filesize").toLong().coerceAtLeast(0), sizeGuess = o.num("filesize_approx").toLong().coerceAtLeast(0),
            rate = o.num("tbr").takeIf { it > 0 } ?: (o.num("vbr").coerceAtLeast(0.0) + o.num("abr").coerceAtLeast(0.0)), channels = o.int("audio_channels"),
            language = o.str("language"), languageRank = o.int("language_preference"), hdr = range != null && range != "SDR",
            protectedMedia = o.bool("has_drm") == true, headers = headers, cookies = cookies(o.str("cookies")), fragments = fragments(o),
            chunk = (o["downloader_options"] as? JsonObject)?.num("http_chunk_size")?.toLong()?.coerceAtLeast(0) ?: 0, note = o.str("format_note"),
        )
    }

    /** `none` is told to be missing; nothing told of a picture beside a sound that is, is missing too. */
    private fun codec(o: JsonObject, key: String, extKey: String): Codec {
        val name = o.str(key)
        val soundOnly = key == "vcodec" && o.int("height") == 0 &&
            (o.str("resolution") == "audio only" || (o.str(extKey) == "none" && o.str("acodec").let { it != null && it != "none" }))
        return when {
            name == "none" -> Codec.None
            name != null && name != "unknown" -> Codec.Named(name)
            soundOnly -> Codec.None
            else -> Codec.Unknown
        }
    }

    /** The reader's cookies for a stream (`a="1"; Domain=.x; Path=/; …; b=2; Domain=…`) as a browser sends them: `a=1; b=2`. */
    internal fun cookies(all: String?): String? {
        if (all.isNullOrBlank()) return null
        val parts = mutableListOf<String>()
        var quoted = false
        var from = 0
        for (i in all.indices) {
            if (all[i] == '"') quoted = !quoted
            if (all[i] == ';' && !quoted) {
                parts += all.substring(from, i)
                from = i + 1
            }
        }
        parts += all.substring(from)
        val about = setOf("domain", "path", "expires", "max-age", "secure", "httponly", "samesite", "version", "port", "discard", "comment")
        return parts.mapNotNull { p ->
            val name = p.substringBefore('=').trim()
            if (name.isEmpty() || '=' !in p || name.lowercase() in about) return@mapNotNull null
            val value = p.substringAfter('=').trim().let { v -> if (v.length >= 2 && v.startsWith('"') && v.endsWith('"')) v.substring(1, v.length - 1).replace("\\\"", "\"") else v }
            if (value.any { it < ' ' }) null else "$name=$value"
        }.joinToString("; ").takeIf { it.isNotEmpty() }
    }

    private fun fragments(o: JsonObject): List<Fragment> {
        val list = o["fragments"] as? JsonArray ?: return emptyList()
        val base = o.str("fragment_base_url")
        return list.take(MAX_FRAGMENTS).mapNotNull { e ->
            val f = e as? JsonObject ?: return@mapNotNull null
            val url = f.str("url") ?: f.str("path")?.let { path -> base?.let { Address.join(it, path) } } ?: return@mapNotNull null
            val range = f["byte_range"] as? JsonObject
            val text = f.str("range")?.split('-')
            Fragment(
                url, from = range?.num("start")?.toLong() ?: text?.getOrNull(0)?.toLongOrNull() ?: -1,
                // The reader's range ends before its end; the text's includes it.
                to = range?.num("end")?.toLong()?.minus(1) ?: text?.getOrNull(1)?.toLongOrNull() ?: -1, seconds = f.num("duration").coerceAtLeast(0.0),
            )
        }
    }

    private fun subtitles(o: JsonObject): List<PageSubtitle> {
        fun read(key: String, automatic: Boolean) = (o[key] as? JsonObject).orEmpty().mapNotNull { (code, v) ->
            if (code == "live_chat" || code == "danmaku" || code == "rechat") return@mapNotNull null
            val files = (v as? JsonArray).orEmpty().mapNotNull { f ->
                val j = f as? JsonObject ?: return@mapNotNull null
                val url = j.str("url")?.takeIf { it.startsWith("http") } ?: return@mapNotNull null
                val headers = (j["http_headers"] as? JsonObject)?.mapNotNull { (k, h) -> (h as? JsonPrimitive)?.contentOrNull?.let { k to it } }?.toMap().orEmpty()
                PageSubtitle.File(j.str("ext") ?: "vtt", url, j.str("protocol") ?: "https", headers) to j.str("name")
            }
            if (files.isEmpty()) return@mapNotNull null
            PageSubtitle(code, files.firstNotNullOfOrNull { it.second }?.trim()?.takeIf { it.isNotEmpty() } ?: code, automatic, files.map { it.first })
        }
        return read("subtitles", false) + read("automatic_captions", true)
    }

    private fun chapters(o: JsonObject): List<Chapter> = (o["chapters"] as? JsonArray).orEmpty().take(400).mapNotNull { e ->
        val c = e as? JsonObject ?: return@mapNotNull null
        val from = c.num("start_time")
        val to = c.num("end_time")
        if (to > from && from >= 0) Chapter(c.str("title")?.trim().orEmpty(), from, to) else null
    }

    /** The video's picture: the site's own, else the largest of those it lists. */
    private fun picture(o: JsonObject): String? {
        val own = o.str("thumbnail")?.takeIf { it.startsWith("http") }
        if (own != null) return own
        return (o["thumbnails"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }
            .filter { it.str("url")?.startsWith("http") == true }
            .maxByOrNull { it.int("width").toLong() * it.int("height") }?.str("url")
    }

    /** The site as people call it: `YouTube`, `Vimeo`, else its host's name. */
    private fun siteOf(o: JsonObject, page: String): String {
        val key = (o.str("extractor_key") ?: o.str("extractor") ?: "").substringBefore(':')
        val host = Address.host(page)?.removePrefix("www.")
        if (key.isEmpty() || key.equals("generic", true) || key.equals("html5mediaembed", true)) return host ?: page
        val known = NAMES[key.lowercase().removeSuffix("tab").removeSuffix("playlist")]
        return known ?: host ?: key
    }

    private val NAMES = mapOf(
        "youtube" to "YouTube", "vimeo" to "Vimeo", "dailymotion" to "Dailymotion", "facebook" to "Facebook", "instagram" to "Instagram",
        "tiktok" to "TikTok", "twitter" to "X", "soundcloud" to "SoundCloud", "twitch" to "Twitch", "reddit" to "Reddit", "bilibili" to "Bilibili",
        "bandcamp" to "Bandcamp", "mixcloud" to "Mixcloud", "rumble" to "Rumble", "boomplay" to "Boomplay", "audiomack" to "Audiomack",
    )

    private fun JsonObject.prim(k: String): JsonPrimitive? = (this[k] as? JsonPrimitive)?.takeIf { it !is JsonNull }
    private fun JsonObject.str(k: String): String? = prim(k)?.contentOrNull
    private fun JsonObject.num(k: String): Double = prim(k)?.doubleOrNull?.takeIf { it.isFinite() } ?: 0.0
    private fun JsonObject.int(k: String, none: Int = 0): Int = prim(k)?.doubleOrNull?.takeIf { it.isFinite() && it in -2e9..2e9 }?.toInt() ?: none
    private fun JsonObject.bool(k: String): Boolean? = prim(k)?.booleanOrNull
}
