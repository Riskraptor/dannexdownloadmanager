package com.example.naming

import java.net.URLDecoder
import java.nio.charset.StandardCharsets

/**
 * Formats noisy filenames and page titles into clean human-readable display titles,
 * mirroring DDM's `nice_title` conventions (`crates/engine/src/naming/titles.rs`).
 */
object TitleFormatter {

    private val bracketTagRegex = Regex("""\[[^\]]{2,32}]""")
    private val releaseNoiseRegex = Regex(
        """(?i)\b(web-?dl|webrip|bluray|blu-ray|bdrip|hdrip|dvdrip|x264|x265|h\.?264|h\.?265|hevc|av1|aac|ac3|dts|10bit|hdr10?|uhd|proper|repack|remux)\b"""
    )
    private val resolutionSuffixRegex = Regex("""(?i)\b(2160p|1080p|720p|480p|360p)\b""")
    private val sitePrefixRegex = Regex("""^(?i)(www\.[a-z0-9.-]+\s*[-–|:]\s*)""")
    private val multiSpaceRegex = Regex("""\s{2,}""")

    /**
     * Produces a clean display title from [rawTitle] or falls back to [fileName].
     */
    fun niceTitle(rawTitle: String?, fileName: String): String {
        val source = rawTitle?.takeIf { it.isNotBlank() } ?: fileName.substringBeforeLast('.')
        val decoded = runCatching {
            URLDecoder.decode(source, StandardCharsets.UTF_8.name())
        }.getOrDefault(source)

        var cleaned = decoded
            .replace(sitePrefixRegex, "")
            .replace(bracketTagRegex, " ")

        // Convert dot/underscore separators when title has no spaces (common scene/file naming)
        if (!cleaned.contains(' ')) {
            cleaned = cleaned.replace('.', ' ').replace('_', ' ')
        } else {
            cleaned = cleaned.replace('_', ' ')
        }

        // Remove common streaming/codec noise tags while preserving the core title and year/episode
        val stripped = cleaned
            .replace(releaseNoiseRegex, " ")
            .replace(resolutionSuffixRegex, " ")
            .replace(Regex("""\s*[-–—|]+\s*$"""), "")
            .replace(Regex("""\(\s*\)"""), "")
            .replace(multiSpaceRegex, " ")
            .trim()
            .trim('-', '.', '_')
            .trim()

        return if (stripped.isNotBlank()) stripped else fileName
    }
}
