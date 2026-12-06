package ke.co.kavangi.dannex.naming

import ke.co.kavangi.dannex.data.ClipKinds
import ke.co.kavangi.dannex.data.Settings

/**
 * Which copied links are offered to download (Settings → Clipboard and sharing): a magnet, a
 * file (its address ends in a file's name), a video page DDM can save (YouTube, TikTok…), or,
 * when chosen, any other web page.
 */
object ClipCatch {
    /** The kind of [link] ([ClipKinds]), or null when it is nothing to download. */
    fun kindOf(link: String): String? {
        if (Links.isMagnet(link)) return ClipKinds.TORRENTS
        if (!Links.downloadable(link)) return null
        if (VideoPages.isVideoPage(link)) return ClipKinds.VIDEOS
        val last = runCatching { java.net.URI(link).path }.getOrNull().orEmpty().substringAfterLast('/')
        val ext = last.substringAfterLast('.', "").lowercase()
        val file = ext.isNotEmpty() && ext.length <= 8 && ext.all { it.isLetterOrDigit() } && ext !in PAGES
        return if (file) ClipKinds.FILES else ClipKinds.PAGES
    }

    /** Whether [link], found on the clipboard, is offered under [s]. */
    fun offers(s: Settings, link: String): Boolean = s.clipboardCatch && kindOf(link)?.let { it in s.clipboardKinds } == true

    private val PAGES = setOf("html", "htm", "xhtml", "php", "asp", "aspx", "jsp", "shtml", "cgi", "cfm")
}
