package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import ke.co.kavangi.dannex.video.PageMedia.Kind

/** Tells what an address asked for by a page is, from its name, its type and how it was asked for. */
object Recognise {
    private val STREAM = setOf("m3u8", "mpd", "m3u")
    private val FILES = setOf(
        "apk", "apks", "xapk", "zip", "rar", "7z", "gz", "tgz", "tar", "bz2", "xz", "zst", "iso", "img", "exe", "msi", "dmg", "deb", "rpm", "appimage",
        "pdf", "epub", "mobi", "azw3", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "csv", "torrent", "jar",
        "psd", "cbz", "cbr",
    )

    /** Pieces of a stream: hundreds of them, none worth a line. */
    private val PIECE_EXT = setOf("ts", "m4s", "m4f", "cmfv", "cmfa", "cmft", "fmp4", "mp2t")

    /** Numbered, or the one before the numbers; a film's "part 2" is a file of its own. */
    private val PIECE_NAME = Regex("(^|[/_.-])(init|(seg(ment)?s?|chunk|frag(ment)?s?)(?=[^/]*\\d[^/]*\\.\\w+$)|part(?=[_.-]?\\d{3}))[_.-]?\\d*([_.-]\\w+)*\\.(mp4|m4a|m4v|webm|aac|mp3|vtt)$")
    private val PIECE_ASKED = Regex("(^|&)(sq|range|bytestart)=\\d")

    /** What changes with each request of the same thing. */
    private val VOLATILE = setOf("range", "bytestart", "byteend", "_", "rn", "rbuf", "cachebust", "cachebuster", "cb", "nocache", "sq", "rand")

    /** Names that say nothing about what is in the file. */
    private val DULL = setOf(
        "download", "index", "master", "playlist", "video", "audio", "file", "media", "stream", "manifest", "source", "play", "get", "original",
        "chunklist", "videoplayback", "output", "default", "main", "hls", "dash", "prog_index",
    )

    private val QUALITY = Regex("(?<![0-9a-z])(2160|1440|1080|720|540|480|360|240|144)(p|p60|p50)?(?![0-9a-z])")

    /** The same thing asked for again has the same key. */
    fun key(url: String): String {
        val u = url.substringBefore('#')
        val q = u.substringAfter('?', "")
        if (q.isEmpty()) return u.trimEnd('?')
        val kept = q.split('&').filter { it.substringBefore('=').lowercase() !in VOLATILE }
        return u.substringBefore('?') + if (kept.isEmpty()) "" else "?" + kept.joinToString("&")
    }

    fun path(url: String): String =
        url.substringAfter("://").substringBefore('#').substringBefore('?').let { if ('/' in it) it.substring(it.indexOf('/')) else "/" }

    fun ext(url: String): String = path(url).substringAfterLast('/').let { if ('.' in it) MediaKinds.ext(it) else "" }.takeIf { it.length in 1..8 } ?: ""

    /** The type named in the address itself (`…?mime=video%2Fmp4`), as some sites do. */
    private fun typeIn(url: String): String? = url.substringAfter('?', "").split('&')
        .firstOrNull { p -> TYPE_NAMES.any { p.startsWith("$it=") } }
        ?.substringAfter('=')?.let { Naming.percentDecode(it) }?.lowercase()?.takeIf { '/' in it }?.substringBefore(';')

    private val TYPE_NAMES = listOf("mime", "mime_type", "type", "content_type")

    /** Whether [url] is one piece of a stream, not a thing of its own. */
    fun isPiece(url: String): Boolean {
        val e = ext(url)
        if (e in PIECE_EXT) return true
        if (PIECE_NAME.containsMatchIn(path(url).lowercase())) return true
        // A player that names the bytes it wants in the address: its pieces are no file.
        return e.isEmpty() && PIECE_ASKED.containsMatchIn(url.substringAfter('?', "").lowercase())
    }

    /** What [url] is by its name and [mime]; null when it is nothing to save (a page, a script, a style). */
    fun kind(url: String, mime: String? = null): Kind? {
        if (!Address.isWeb(url)) return null
        val type = (mime?.substringBefore(';')?.trim()?.lowercase()?.takeIf { it.isNotEmpty() } ?: typeIn(url)).orEmpty()
        val ext = ext(url)
        val name = "x.$ext"
        return when {
            type.contains("mpegurl") || type == "application/dash+xml" || ext in STREAM -> Kind.STREAM
            type.startsWith("video/") -> Kind.VIDEO
            type.startsWith("audio/") -> Kind.AUDIO
            type == "text/vtt" || type == "application/x-subrip" || MediaKinds.isSubtitle(name) -> Kind.SUBTITLES
            type.startsWith("image/") -> Kind.IMAGE
            MediaKinds.isVideo(name) -> Kind.VIDEO
            MediaKinds.isAudio(name) -> Kind.AUDIO
            MediaKinds.kind(name) == MediaKinds.Kind.IMAGE -> Kind.IMAGE
            ext in FILES -> Kind.FILE
            type in FILE_TYPES || type.startsWith("application/vnd.android") -> Kind.FILE
            else -> null
        }
    }

    private val FILE_TYPES = setOf("application/octet-stream", "application/zip", "application/pdf", "application/x-bittorrent", "application/epub+zip")

    /**
     * Whether a page's own player asked: Chromium asks for a `<video>`'s or `<audio>`'s file
     * uncompressed and by range.
     */
    fun askedByPlayer(headers: Map<String, String>): Boolean {
        fun h(name: String) = headers.entries.firstOrNull { it.key.equals(name, ignoreCase = true) }?.value.orEmpty()
        return h("Accept-Encoding").startsWith("identity;q=1") || h("Sec-Fetch-Dest") in setOf("video", "audio")
    }

    /** The name [url] is saved under: the address's own when it says something, else [title], with its type's ending. */
    fun name(url: String, kind: Kind, mime: String?, title: String?): String {
        val own = Naming.fileName(null, url)
        val ending = Types.extOf(own)
        val stem = if (ending == null) own else own.dropLast(ending.length + 1)
        val says = stem.length > 2 && stem.lowercase() !in DULL && !stem.all { it.isDigit() || it in "abcdefABCDEF-_" }
        val base = if (says || title.isNullOrBlank()) own else Naming.sanitize(title.trim().take(120)).let { t -> if (ending == null) t else "$t.$ending" }
        if (kind == Kind.STREAM) return (Types.extOf(base)?.let { base.dropLast(it.length + 1) } ?: base) + ".mp4"
        val typed = Types.typed(base, mime)
        if (Types.extOf(typed) != null) return typed
        return when (kind) {
            Kind.VIDEO, Kind.STREAM -> "$typed.mp4"
            Kind.AUDIO -> "$typed.mp3"
            Kind.SUBTITLES -> "$typed.vtt"
            Kind.IMAGE -> "$typed.jpg"
            Kind.FILE -> typed
        }
    }

    /** The picture's height an address or a name tells ("…_1080p.mp4", "/720/"), or null. */
    fun qualityIn(text: String): Int? = QUALITY.find(text.lowercase())?.groupValues?.get(1)?.toInt()
}
