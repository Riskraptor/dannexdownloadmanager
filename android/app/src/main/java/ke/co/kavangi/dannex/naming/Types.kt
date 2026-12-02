package ke.co.kavangi.dannex.naming

/**
 * A file's type (its `Content-Type`) in its name, as browsers and the desktop do
 * (`crates/engine/src/naming/types.rs`, ported exactly): an address like `https://host/d/abc123`
 * sent as an APK gives `abc123.apk`; a server script's name (`download.php?id=7`) sent as a ZIP
 * gives `download.zip`.
 */
object Types {

    /** The usual extension of a file of MIME type [mime] (parameters ignored), null when it tells nothing. */
    fun extOfType(mime: String): String? {
        val m = mime.substringBefore(';').trim().lowercase()
        return when (m) {
            // Programs and packages.
            "application/vnd.android.package-archive" -> "apk"
            "application/x-msdownload", "application/x-msdos-program", "application/x-ms-dos-executable",
            "application/vnd.microsoft.portable-executable", "application/x-dosexec" -> "exe"
            "application/x-msi", "application/x-ms-installer", "application/x-ole-storage" -> "msi"
            "application/x-apple-diskimage" -> "dmg"
            "application/vnd.debian.binary-package", "application/x-debian-package" -> "deb"
            "application/x-rpm", "application/x-redhat-package-manager" -> "rpm"
            "application/x-iso9660-image" -> "iso"
            "application/java-archive", "application/x-java-archive" -> "jar"
            "application/x-bittorrent" -> "torrent"
            "application/metalink4+xml" -> "meta4"
            "application/x-appimage", "application/vnd.appimage" -> "AppImage"
            // Archives.
            "application/zip", "application/x-zip-compressed", "application/x-zip" -> "zip"
            "application/vnd.rar", "application/x-rar-compressed", "application/x-rar" -> "rar"
            "application/x-7z-compressed" -> "7z"
            "application/gzip", "application/x-gzip" -> "gz"
            "application/x-tar" -> "tar"
            "application/x-bzip2" -> "bz2"
            "application/x-xz" -> "xz"
            "application/zstd" -> "zst"
            // Documents.
            "application/pdf" -> "pdf"
            "application/epub+zip" -> "epub"
            "application/x-mobipocket-ebook" -> "mobi"
            "application/msword" -> "doc"
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" -> "docx"
            "application/vnd.ms-excel" -> "xls"
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" -> "xlsx"
            "application/vnd.ms-powerpoint" -> "ppt"
            "application/vnd.openxmlformats-officedocument.presentationml.presentation" -> "pptx"
            "application/vnd.oasis.opendocument.text" -> "odt"
            "application/vnd.oasis.opendocument.spreadsheet" -> "ods"
            "application/vnd.oasis.opendocument.presentation" -> "odp"
            "application/rtf", "text/rtf" -> "rtf"
            "text/plain" -> "txt"
            "text/csv" -> "csv"
            "text/html" -> "html"
            "application/json" -> "json"
            "application/xml", "text/xml" -> "xml"
            "text/calendar" -> "ics"
            "text/vcard" -> "vcf"
            // Pictures.
            "image/jpeg", "image/pjpeg" -> "jpg"
            "image/png" -> "png"
            "image/gif" -> "gif"
            "image/webp" -> "webp"
            "image/avif" -> "avif"
            "image/heic" -> "heic"
            "image/svg+xml" -> "svg"
            "image/bmp" -> "bmp"
            "image/tiff" -> "tif"
            "image/x-icon", "image/vnd.microsoft.icon" -> "ico"
            // Sound.
            "audio/mpeg", "audio/mp3", "audio/mpeg3", "audio/x-mpeg" -> "mp3"
            "audio/mp4", "audio/x-m4a", "audio/m4a" -> "m4a"
            "audio/aac", "audio/x-aac" -> "aac"
            "audio/ogg", "audio/vorbis" -> "ogg"
            "audio/opus" -> "opus"
            "audio/wav", "audio/x-wav", "audio/wave" -> "wav"
            "audio/flac", "audio/x-flac" -> "flac"
            "audio/webm" -> "weba"
            "audio/x-ms-wma" -> "wma"
            "audio/midi", "audio/x-midi" -> "mid"
            // Video.
            "video/mp4", "video/x-m4v" -> "mp4"
            "video/webm" -> "webm"
            "video/x-matroska" -> "mkv"
            "video/quicktime" -> "mov"
            "video/x-msvideo" -> "avi"
            "video/mpeg" -> "mpg"
            "video/mp2t" -> "ts"
            "video/3gpp" -> "3gp"
            "video/x-flv" -> "flv"
            "video/x-ms-wmv" -> "wmv"
            "application/vnd.apple.mpegurl", "application/x-mpegurl", "audio/mpegurl" -> "m3u8"
            "application/dash+xml" -> "mpd"
            // Fonts.
            "font/ttf", "application/x-font-ttf" -> "ttf"
            "font/otf" -> "otf"
            "font/woff" -> "woff"
            "font/woff2" -> "woff2"
            else -> null
        }
    }

    /** A server's scripts and pages: never a file's own extension. */
    private val SCRIPTS = listOf(
        "php", "php3", "php4", "php5", "phtml", "asp", "aspx", "ashx", "axd", "jsp", "jspx", "do",
        "action", "cgi", "pl", "cfm", "htm", "html", "shtml", "xhtml",
    )

    /**
     * The extension of [name]: the word after its last dot when it is one (1 to 9 ASCII letters
     * or digits, with a letter in it or three digits: `.001`); `v1.2` and `Song 2.0` have none.
     */
    fun extOf(name: String): String? {
        val dot = name.lastIndexOf('.')
        if (dot < 0) return null
        val stem = name.substring(0, dot)
        val ext = name.substring(dot + 1)
        val word = stem.isNotBlank() && ext.length in 1..9 && ext.all { it.isAsciiLetterOrDigit() }
        val named = ext.any { it.isAsciiLetter() } || ext.length == 3
        return if (word && named) ext else null
    }

    /**
     * [name] with the extension of its type [mime] when it has none, or in place of a server
     * script's; any other extension is kept (the name's own word is trusted over a type servers
     * often get wrong: `.mkv` sent as `video/mp4`).
     */
    fun typed(name: String, mime: String?): String {
        val want = mime?.let(::extOfType) ?: return name
        val ext = extOf(name) ?: return "$name.$want"
        return when {
            ext.equals(want, ignoreCase = true) -> name
            SCRIPTS.any { it.equals(ext, ignoreCase = true) } -> name.substring(0, name.length - ext.length - 1) + "." + want
            else -> name
        }
    }

    private fun Char.isAsciiLetter() = this in 'a'..'z' || this in 'A'..'Z'
    private fun Char.isAsciiLetterOrDigit() = isAsciiLetter() || this in '0'..'9'
}
