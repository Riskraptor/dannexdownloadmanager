package ke.co.kavangi.dannex.video

/**
 * A page a video or a song is looked for on, as the person's browser had it: its address, and
 * what that browser sent the site (kept for this look-up and its download only).
 */
data class PageRef(
    val url: String,
    val title: String? = null,
    val cookies: String? = null,
    val userAgent: String? = null,
    val referer: String? = null,
    /** From a private tab: nothing about it is remembered (no last choice, no history, no log line). */
    val privately: Boolean = false,
) {
    /** Never the cookies in a log or a crash report. */
    override fun toString(): String = if (privately) "PageRef(private)" else "PageRef($url)"
}

/** What a page holds or asked for while it loaded: a file, or a stream's playlist. */
data class PageMedia(
    val url: String,
    val kind: Kind,
    val mime: String? = null,
    /** Its size in bytes; -1 while unknown. */
    val size: Long = -1,
    val title: String? = null,
    /** What the page sent with its own request for it (a site may refuse it without). */
    val headers: Map<String, String> = emptyMap(),
) {
    enum class Kind { VIDEO, AUDIO, STREAM, SUBTITLES, IMAGE, FILE }

    override fun toString(): String = "PageMedia($kind)"
}
