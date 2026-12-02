package ke.co.kavangi.dannex.naming

/** What kind of file a name is, by its extension: what the player opens, what installs. */
object MediaKinds {

    private val VIDEO = setOf(
        "mp4", "m4v", "mkv", "webm", "mov", "avi", "mpg", "mpeg", "ts", "m2ts", "mts", "3gp", "flv", "wmv", "ogv",
    )
    private val AUDIO = setOf(
        "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wav", "weba", "wma", "mka", "alac", "aiff", "mid",
    )
    private val SUBTITLES = setOf("srt", "vtt", "ass", "ssa", "ttml")
    private val IMAGES = setOf("jpg", "jpeg", "png", "gif", "webp", "avif", "heic", "bmp", "svg", "tif", "tiff")
    private val ARCHIVES = setOf("zip", "rar", "7z", "gz", "tar", "bz2", "xz", "zst", "iso")
    private val DOCUMENTS = setOf("pdf", "epub", "mobi", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "txt", "csv")

    fun ext(name: String): String = name.substringAfterLast('.', "").lowercase()

    fun isVideo(name: String) = ext(name) in VIDEO
    fun isAudio(name: String) = ext(name) in AUDIO
    fun isPlayable(name: String) = isVideo(name) || isAudio(name)
    fun isSubtitle(name: String) = ext(name) in SUBTITLES
    fun isApk(name: String) = ext(name) == "apk"
    fun isTorrent(name: String) = ext(name) == "torrent"

    /** The list's icon for a file. */
    enum class Kind { VIDEO, AUDIO, IMAGE, ARCHIVE, DOCUMENT, APP, TORRENT, OTHER }

    fun kind(name: String): Kind = when (ext(name)) {
        in VIDEO -> Kind.VIDEO
        in AUDIO -> Kind.AUDIO
        in IMAGES -> Kind.IMAGE
        in ARCHIVES -> Kind.ARCHIVE
        in DOCUMENTS -> Kind.DOCUMENT
        "apk", "exe", "msi", "dmg", "deb", "rpm", "appimage" -> Kind.APP
        "torrent" -> Kind.TORRENT
        else -> Kind.OTHER
    }

    /** A MIME type for [name], for the system's viewers and the saved file's entry. */
    fun mimeOf(name: String): String = when (ext(name)) {
        "apk" -> "application/vnd.android.package-archive"
        "mp4", "m4v" -> "video/mp4"
        "mkv" -> "video/x-matroska"
        "webm" -> "video/webm"
        "mov" -> "video/quicktime"
        "avi" -> "video/x-msvideo"
        "ts", "m2ts", "mts" -> "video/mp2t"
        "3gp" -> "video/3gpp"
        "mp3" -> "audio/mpeg"
        "m4a" -> "audio/mp4"
        "aac" -> "audio/aac"
        "ogg", "oga" -> "audio/ogg"
        "opus" -> "audio/opus"
        "flac" -> "audio/flac"
        "wav" -> "audio/wav"
        "srt" -> "application/x-subrip"
        "vtt" -> "text/vtt"
        "torrent" -> "application/x-bittorrent"
        "pdf" -> "application/pdf"
        "zip" -> "application/zip"
        "jpg", "jpeg" -> "image/jpeg"
        "png" -> "image/png"
        "gif" -> "image/gif"
        "webp" -> "image/webp"
        "txt" -> "text/plain"
        else -> android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext(name))
            ?: "application/octet-stream"
    }
}
