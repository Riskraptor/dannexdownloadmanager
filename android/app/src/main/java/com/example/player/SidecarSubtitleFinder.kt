package com.example.player

import androidx.media3.common.MimeTypes
import com.example.naming.FileTypes
import com.example.torrent.TorrentFileItem
import java.io.File
import java.util.Locale

data class SidecarSubtitle(
    val label: String,
    val language: String,
    val uriString: String,
    val mimeType: String
)

/**
 * Discovers sidecar subtitle files (`.srt`, `.vtt`, `.ass`) adjacent to a played video
 * and orders them with [preferredLanguage] first.
 */
object SidecarSubtitleFinder {

    fun findForLocalFile(videoPath: String, preferredLanguage: String): List<SidecarSubtitle> {
        val videoFile = File(videoPath)
        val parent = videoFile.parentFile ?: return emptyList()
        if (!parent.exists() || !parent.isDirectory) return emptyList()

        val videoStem = videoFile.nameWithoutExtension.lowercase(Locale.ROOT)
        val candidates = parent.listFiles()
            ?.filter { it.isFile && FileTypes.isSubtitleFile(it.name) }
            ?.filter { sub ->
                val subStem = sub.nameWithoutExtension.lowercase(Locale.ROOT)
                subStem == videoStem || subStem.startsWith("$videoStem.")
            }
            .orEmpty()

        return candidates.map { file ->
            val lang = inferLanguageTag(file.nameWithoutExtension, videoStem)
            SidecarSubtitle(
                label = file.name,
                language = lang,
                uriString = file.toURI().toString(),
                mimeType = mimeTypeFor(file.name)
            )
        }.sortedWith(languagePriorityComparator(preferredLanguage))
    }

    fun findInTorrentFiles(
        infoHash: String,
        videoFile: TorrentFileItem,
        allFiles: List<TorrentFileItem>,
        preferredLanguage: String
    ): List<SidecarSubtitle> {
        val videoParent = videoFile.path.substringBeforeLast('/', "")
        val videoStem = videoFile.name.substringBeforeLast('.').lowercase(Locale.ROOT)

        return allFiles
            .filter { FileTypes.isSubtitleFile(it.name) }
            .filter { sub ->
                val subParent = sub.path.substringBeforeLast('/', "")
                val subStem = sub.name.substringBeforeLast('.').lowercase(Locale.ROOT)
                subParent == videoParent && (subStem == videoStem || subStem.startsWith("$videoStem."))
            }
            .map { sub ->
                val lang = inferLanguageTag(sub.name.substringBeforeLast('.'), videoStem)
                SidecarSubtitle(
                    label = sub.name,
                    language = lang,
                    uriString = "${TorrentStreamDataSource.SCHEME}://$infoHash/${sub.index}",
                    mimeType = mimeTypeFor(sub.name)
                )
            }
            .sortedWith(languagePriorityComparator(preferredLanguage))
    }

    private fun inferLanguageTag(subStem: String, videoStem: String): String {
        val suffix = subStem.lowercase(Locale.ROOT)
            .removePrefix(videoStem.lowercase(Locale.ROOT))
            .trim('.', '_', '-', ' ')
        return suffix.takeIf { it.isNotBlank() } ?: "und"
    }

    private fun mimeTypeFor(fileName: String): String {
        return when (fileName.substringAfterLast('.', "").lowercase(Locale.ROOT)) {
            "vtt" -> MimeTypes.TEXT_VTT
            "ass", "ssa" -> MimeTypes.TEXT_SSA
            else -> MimeTypes.APPLICATION_SUBRIP
        }
    }

    private fun languagePriorityComparator(preferredLanguage: String): Comparator<SidecarSubtitle> {
        val pref = preferredLanguage.trim().lowercase(Locale.ROOT)
        return Comparator { a, b ->
            val aMatch = pref.isNotEmpty() && a.language.startsWith(pref)
            val bMatch = pref.isNotEmpty() && b.language.startsWith(pref)
            when {
                aMatch && !bMatch -> -1
                !aMatch && bMatch -> 1
                else -> a.label.compareTo(b.label, ignoreCase = true)
            }
        }
    }
}
