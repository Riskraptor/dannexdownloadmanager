package ke.co.kavangi.dannex.video

/**
 * A helper's words made DDM's own, as the desktop's (`crates/tools/src/words.rs`): what reads
 * the pages is a part of DDM, so its name, its tags and its advice about its own commands never
 * reach a person. Words without any of them stay exactly as they are.
 */
object Words {
    private const val DDM = "DDM"

    /** The helpers by their programs' names, longest first. */
    private val HELPERS = listOf(
        "youtube-dl", "yt-dlp.exe", "yt_dlp", "yt-dlp", "ytdlp", "gallery-dl", "gallery_dl", "ffprobe", "ffmpeg", "quickjs", "qjs",
    )
    private val NAME = Regex("(?i)(?<![A-Za-z0-9_/.-])(" + HELPERS.joinToString("|") { Regex.escape(it) } + ")(?![A-Za-z0-9_-])")
    private val LEVEL = Regex("^(?:ERROR|WARNING):\\s*")
    private val TAG = Regex("^\\[[a-z0-9][A-Za-z0-9:+._-]*]\\s+")
    private val FAILED = Regex("(?i)^(?:" + HELPERS.joinToString("|") { Regex.escape(it) } + ")(?: failed)?:\\s+")

    /** Sentences about the helper's own pages, commands and reports: advice nobody can follow in DDM. */
    private val ADVICE = listOf(
        "report this issue", "issue template", "github.com/yt-dlp", "github.com/ytdl-org", "github.com/mikf", "filling out the",
        "confirm you are on the latest version", "for how to manually pass cookies", "see  http", "wiki/faq", "wiki/extractors",
    )
    private val OPTION = Regex("(?:^|[\\s(`'\"])--?[a-z][a-z0-9-]{2,}")

    fun own(text: String): String {
        val trimmed = text.trim()
        val mentions = NAME.containsMatchIn(trimmed) || LEVEL.containsMatchIn(trimmed) || TAG.containsMatchIn(trimmed) ||
            ADVICE.any { trimmed.contains(it, ignoreCase = true) } || OPTION.containsMatchIn(trimmed)
        if (!mentions) return text
        var s = trimmed
        // "ERROR: [youtube] abc: …": the tags come off as often as they are nested.
        while (true) {
            val next = s.replaceFirst(LEVEL, "").replaceFirst(FAILED, "").replaceFirst(TAG, "")
            if (next == s) break
            s = next
        }
        val kept = sentences(s).filter { x -> ADVICE.none { x.contains(it, ignoreCase = true) } && !OPTION.containsMatchIn(x) }
        s = (if (kept.isEmpty()) sentences(s).take(1) else kept).joinToString(" ")
        s = s.replace(NAME, DDM).replace(Regex("\\s{2,}"), " ").trim().trimEnd(';', ',')
        return s.ifEmpty { "$DDM couldn't read this page" }
    }

    /** [s] in sentences: cut after a period, a question mark or a semicolon followed by a space. */
    private fun sentences(s: String): List<String> {
        val out = mutableListOf<String>()
        var from = 0
        var i = 0
        while (i < s.length) {
            val c = s[i]
            val ends = c == '\n' || ((c == '.' || c == '?' || c == '!' || c == ';') && (i + 1 == s.length || s[i + 1].isWhitespace()))
            if (ends) {
                s.substring(from, i + 1).trim().takeIf { it.isNotEmpty() }?.let(out::add)
                from = i + 1
            }
            i++
        }
        s.substring(from.coerceAtMost(s.length)).trim().takeIf { it.isNotEmpty() }?.let(out::add)
        return out
    }
}

/** Why a page gave no video, in kinds the app has its own words for. */
enum class Why {
    /** The phone has no network, or the site didn't answer. */
    NETWORK,

    /** The video isn't there (deleted, a wrong address). */
    GONE,

    /** Only for people signed in to the site (or friends, members). */
    SIGN_IN,

    /** The site asks whether a person is there, or had enough of this network for now. */
    BLOCKED,

    /** Not shown in this country. */
    COUNTRY,

    /** A live broadcast or a premiere that hasn't begun. */
    NOT_YET,

    /** Encrypted with a protection system (DRM): never attempted. */
    PROTECTED,

    /** No video on this page, or a site DDM can't read. */
    NONE,

    /** It took too long. */
    SLOW,

    /** DDM's own part that reads pages didn't start on this phone. */
    TOOLS,

    /** Too little free space on the phone to get it ready. */
    ROOM,

    /** Its picture and its sound are kinds no file on the phone holds together. */
    CANT_JOIN,

    /** Something else: the site's own words say it. */
    OTHER,
    ;

    /** Whether a second try with nothing changed could work. */
    val passing get() = this == NETWORK || this == BLOCKED || this == SLOW || this == OTHER
}

/** A look that brought nothing: its kind, and the site's own words for it (DDM's when it has some). */
class LookFailed(val why: Why, val words: String? = null) : Exception("${why.name}: ${words.orEmpty()}")

object Failures {
    private val KINDS = listOf(
        Why.PROTECTED to listOf("drm protected", "drm-protected", "is drm", "has drm"),
        Why.NOT_YET to listOf(
            "will begin in", "premieres in", "premiere will begin", "live event will begin", "has not started", "hasn't started", "is upcoming",
            "stream is offline", "channel is not currently live", "is not live",
        ),
        Why.BLOCKED to listOf(
            "not a bot", "captcha", "too many requests", "http error 429", "rate-limit", "rate limit", "try again later", "unusual traffic",
            "cloudflare", "akamai", "anti-bot", "impersonat",
        ),
        Why.SIGN_IN to listOf(
            "sign in", "log in", "login required", "logged in", "logged-in", "cookies", "registered users", "members-only", "members only",
            "private video", "video is private", "is private", "only available for", "subscriber", "confirm your age", "age-restricted", "account",
            "authentication", "requires payment", "purchase", "http error 401",
        ),
        Why.COUNTRY to listOf("not available in your country", "geo restrict", "geo-restrict", "georestrict", "your location", "your region", "in your country"),
        Why.GONE to listOf(
            "http error 404", "http error 410", "not found", "video unavailable", "has been removed", "been deleted", "no longer available",
            "does not exist", "doesn't exist", "was deleted", "account has been terminated", "this video is unavailable", "isn't available anymore",
        ),
        Why.NONE to listOf(
            "unsupported url", "no video formats", "no video could be found", "there is no video", "no video in this", "no media found",
            "no formats found", "requested format is not available", "only images are available", "is not a valid url", "no playable", "could not find any video",
        ),
        Why.NETWORK to listOf(
            "unable to resolve", "failed to resolve", "name or service not known", "no address associated", "network is unreachable", "timed out",
            "timeout", "connection refused", "connection reset", "connection aborted", "remote end closed", "ssl", "certificate", "temporary failure",
            "unable to connect", "no route to host", "incomplete read", "http error 5",
        ),
    )

    /** What the page reader printed as errors, as a kind and the site's words. */
    fun of(err: String): LookFailed {
        val line = err.lineSequence().map { it.trim() }.lastOrNull { it.startsWith("ERROR:") }
            ?: err.lineSequence().map { it.trim() }.lastOrNull { it.isNotEmpty() && !it.startsWith("WARNING:") }
            ?: return LookFailed(Why.OTHER)
        // A crash of the reader itself ends in Python's own words, not in an ERROR line.
        if (!line.startsWith("ERROR:") && (err.contains("Traceback (most recent call last)") || err.contains("Fatal Python error"))) {
            return LookFailed(Why.TOOLS)
        }
        val lower = line.lowercase()
        val why = KINDS.firstOrNull { (_, words) -> words.any { it in lower } }?.first ?: Why.OTHER
        val said = Words.own(line).take(300)
        return LookFailed(why, said.takeIf { it.isNotBlank() })
    }
}
