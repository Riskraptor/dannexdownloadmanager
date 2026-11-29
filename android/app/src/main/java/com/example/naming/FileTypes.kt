package com.example.naming

import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.util.Locale

/**
 * Resolves canonical file extensions from MIME types and Content-Disposition / URLs,
 * matching DDM's desktop naming rules (`crates/engine/src/naming/types.rs`).
 */
object FileTypes {

    private val scriptExtensions = setOf(
        "php", "php3", "php4", "php5", "phtml",
        "asp", "aspx", "jsp", "jspx",
        "cgi", "pl", "py", "do", "action", "dll", "fcgi"
    )

    private val mimeToExt = mapOf(
        "video/mp4" to "mp4",
        "video/x-matroska" to "mkv",
        "video/webm" to "webm",
        "video/quicktime" to "mov",
        "video/x-msvideo" to "avi",
        "video/mpeg" to "mpg",
        "video/mp2t" to "ts",
        "video/3gpp" to "3gp",
        "audio/mpeg" to "mp3",
        "audio/mp3" to "mp3",
        "audio/mp4" to "m4a",
        "audio/aac" to "aac",
        "audio/ogg" to "ogg",
        "audio/opus" to "opus",
        "audio/flac" to "flac",
        "audio/wav" to "wav",
        "audio/x-wav" to "wav",
        "audio/webm" to "weba",
        "application/x-bittorrent" to "torrent",
        "application/vnd.android.package-archive" to "apk",
        "application/zip" to "zip",
        "application/x-zip-compressed" to "zip",
        "application/x-7z-compressed" to "7z",
        "application/x-rar-compressed" to "rar",
        "application/vnd.rar" to "rar",
        "application/gzip" to "gz",
        "application/x-gzip" to "gz",
        "application/x-tar" to "tar",
        "application/x-xz" to "xz",
        "application/x-bzip2" to "bz2",
        "application/x-iso9660-image" to "iso",
        "application/pdf" to "pdf",
        "application/epub+zip" to "epub",
        "application/msword" to "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" to "docx",
        "application/vnd.ms-excel" to "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" to "xlsx",
        "application/vnd.ms-powerpoint" to "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" to "pptx",
        "application/json" to "json",
        "text/plain" to "txt",
        "text/html" to "html",
        "text/csv" to "csv",
        "text/vtt" to "vtt",
        "application/x-subrip" to "srt",
        "image/jpeg" to "jpg",
        "image/jpg" to "jpg",
        "image/png" to "png",
        "image/webp" to "webp",
        "image/gif" to "gif",
        "image/svg+xml" to "svg",
        "application/octet-stream" to "bin",
        "application/x-msdownload" to "exe",
        "application/x-msi" to "msi",
        "application/x-debian-package" to "deb",
        "application/x-rpm" to "rpm",
        "application/x-apple-diskimage" to "dmg"
    )

    private val videoExtensions = setOf("mp4", "mkv", "webm", "mov", "avi", "mpg", "mpeg", "ts", "m4v", "3gp")
    private val audioExtensions = setOf("mp3", "m4a", "aac", "ogg", "opus", "flac", "wav", "weba")
    private val subtitleExtensions = setOf("srt", "vtt", "ass", "ssa")

    /**
     * Returns the canonical lowercase file extension (without dot) for a Content-Type header,
     * stripping parameters like `; charset=utf-8`. Returns null if unknown or generic binary.
     */
    fun extOfType(contentType: String?): String? {
        if (contentType.isNullOrBlank()) return null
        val mime = contentType.substringBefore(';').trim().lowercase(Locale.ROOT)
        if (mime.isEmpty() || mime == "application/octet-stream") return null
        return mimeToExt[mime]
    }

    /**
     * Ensures [fileName] has an appropriate extension based on [contentType].
     * - If [fileName] has no extension, appends the MIME extension (if known).
     * - If [fileName] ends in a server script extension (`.php`, `.aspx`, `.cgi`, etc.),
     *   replaces that script extension with the MIME extension (if known).
     * - Preserves existing meaningful extensions (e.g., `.mkv`, `.tar.gz`).
     */
    fun typed(fileName: String, contentType: String?): String {
        val sanitized = sanitizeFileName(fileName).ifEmpty { "download" }
        val resolvedExt = extOfType(contentType) ?: return sanitized

        val dotIdx = sanitized.lastIndexOf('.')
        if (dotIdx <= 0 || dotIdx == sanitized.length - 1) {
            return "$sanitized.$resolvedExt"
        }

        val currentExt = sanitized.substring(dotIdx + 1).lowercase(Locale.ROOT)
        return if (currentExt in scriptExtensions) {
            val base = sanitized.substring(0, dotIdx).ifEmpty { "download" }
            "$base.$resolvedExt"
        } else {
            sanitized
        }
    }

    /**
     * Extracts a filename from an HTTP `Content-Disposition` header, supporting both
     * RFC 5987 `filename*=UTF-8''...` and standard `filename="..."`.
     */
    fun parseContentDispositionFilename(header: String?): String? {
        if (header.isNullOrBlank()) return null

        // Prefer RFC 5987 filename*=
        val extRegex = Regex("""filename\*\s*=\s*(?:UTF-8|utf-8)''([^;]+)""")
        extRegex.find(header)?.groupValues?.getOrNull(1)?.let { encoded ->
            val decoded = runCatching {
                URLDecoder.decode(encoded.trim().trim('"'), StandardCharsets.UTF_8.name())
            }.getOrNull()
            if (!decoded.isNullOrBlank()) {
                return sanitizeFileName(decoded)
            }
        }

        // Standard filename=
        val stdRegex = Regex("""filename\s*=\s*"([^"]+)"|filename\s*=\s*([^;\s]+)""")
        val match = stdRegex.find(header)
        val raw = match?.groupValues?.getOrNull(1)?.takeIf { it.isNotEmpty() }
            ?: match?.groupValues?.getOrNull(2)?.takeIf { it.isNotEmpty() }
        return raw?.let { sanitizeFileName(it) }?.takeIf { it.isNotEmpty() }
    }

    /**
     * Resolves the best filename from Content-Disposition, fallback URL path, and Content-Type.
     */
    fun resolveFileName(
        url: String,
        contentDisposition: String?,
        contentType: String?,
        explicitName: String? = null
    ): String {
        val candidate = explicitName?.takeIf { it.isNotBlank() }
            ?: parseContentDispositionFilename(contentDisposition)
            ?: extractNameFromUrl(url)
            ?: "download"
        return typed(candidate, contentType)
    }

    fun extractNameFromUrl(url: String): String? {
        val withoutFragment = url.substringBefore('#').substringBefore('?')
        val segment = withoutFragment.trimEnd('/').substringAfterLast('/', "")
        if (segment.isBlank()) return null
        val decoded = runCatching {
            URLDecoder.decode(segment, StandardCharsets.UTF_8.name())
        }.getOrDefault(segment)
        return sanitizeFileName(decoded).takeIf { it.isNotBlank() }
    }

    fun sanitizeFileName(name: String): String {
        // Strip path traversal and characters invalid across Android/Windows/POSIX filesystems
        val base = name.substringAfterLast('/').substringAfterLast('\\')
        return base.replace(Regex("""[<>:"/\\|?*\u0000-\u001F]"""), "_")
            .trim()
            .trim('.')
    }

    fun isVideoFile(fileName: String): Boolean {
        val ext = fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return ext in videoExtensions
    }

    fun isAudioFile(fileName: String): Boolean {
        val ext = fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return ext in audioExtensions
    }

    fun isPlayableMedia(fileName: String): Boolean = isVideoFile(fileName) || isAudioFile(fileName)

    fun isSubtitleFile(fileName: String): Boolean {
        val ext = fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)
        return ext in subtitleExtensions
    }

    fun isApkFile(fileName: String): Boolean {
        return fileName.substringAfterLast('.', "").lowercase(Locale.ROOT) == "apk"
    }
}
