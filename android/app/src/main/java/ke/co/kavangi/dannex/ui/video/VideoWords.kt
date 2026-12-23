package ke.co.kavangi.dannex.ui.video

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.core.os.ConfigurationCompat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.video.Choice
import ke.co.kavangi.dannex.video.Codec
import ke.co.kavangi.dannex.video.PageSubtitle
import ke.co.kavangi.dannex.video.Why
import java.util.Locale

/** Why a page gave nothing: the heading and what it means. */
internal fun words(why: Why): Pair<Int, Int> = when (why) {
    Why.NETWORK -> R.string.video_why_network to R.string.video_why_network_text
    Why.GONE -> R.string.video_why_gone to R.string.video_why_gone_text
    Why.SIGN_IN -> R.string.video_why_sign_in to R.string.video_why_sign_in_text
    Why.BLOCKED -> R.string.video_why_blocked to R.string.video_why_blocked_text
    Why.COUNTRY -> R.string.video_why_country to R.string.video_why_country_text
    Why.NOT_YET -> R.string.video_why_not_yet to R.string.video_why_not_yet_text
    Why.PROTECTED -> R.string.video_why_protected to R.string.video_why_protected_text
    Why.NONE -> R.string.video_why_none to R.string.video_why_none_text
    Why.SLOW -> R.string.video_why_slow to R.string.video_why_slow_text
    Why.TOOLS -> R.string.video_why_tools to R.string.video_why_tools_text
    Why.ROOM -> R.string.video_why_room to R.string.video_why_room_text
    Why.CANT_JOIN -> R.string.video_why_other to R.string.video_cant_join
    Why.OTHER -> R.string.video_why_other to R.string.video_why_other_text
}

/** Whether DDM on a computer may do better with it: it has more means, and a sign-in of its own. */
internal fun computerHelps(why: Why) = why != Why.PROTECTED && why != Why.GONE && why != Why.NOT_YET && why != Why.NETWORK

/** `1080p`, or `Video` where the site doesn't say. */
@Composable
internal fun qualityName(c: Choice): String = when {
    !c.video -> stringResource(R.string.video_sound_only)
    c.lines > 0 -> ltr("${c.lines}p")
    else -> stringResource(R.string.video_plain)
}

/** A size as shown: `148 MB`, `~148 MB` for a guess; null when it isn't known. */
@Composable
internal fun sizeText(fmt: Formats, size: Long, about: Boolean): String? = when {
    size <= 0 -> null
    about -> stringResource(R.string.video_about_size, fmt.size(size))
    else -> fmt.size(size)
}

/** What a choice is made of: its file, its kind, its size. */
@Composable
internal fun madeOf(c: Choice, fmt: Formats, size: Long = c.size, about: Boolean = c.about): String = listOfNotNull(
    ltr(c.ext.uppercase(Locale.ROOT)),
    c.codec.label.takeIf { it.isNotEmpty() && c.codec != Codec.Family.MP3 }?.let { ltr(it) },
    c.rate.takeIf { !c.video && it > 0 }?.let { stringResource(R.string.video_rate, it) },
    sizeText(fmt, size, about),
).joinToString(" · ")

/** A language by its name in the app's language: `German`, `English (United States)`. */
@Composable
internal fun languageName(code: String): String = nameOf(code, shownIn()) ?: code

/** The language the screen is in now, read where a change of it is seen. */
@Composable
private fun shownIn(): Locale = ConfigurationCompat.getLocales(LocalConfiguration.current)[0] ?: Locale.ROOT

internal fun nameOf(code: String, shownIn: Locale): String? {
    val l = Locale.forLanguageTag(code.removeSuffix("-orig").replace('_', '-'))
    if (l.language.isEmpty()) return null
    return l.getDisplayName(shownIn).takeIf { it.isNotBlank() && !it.equals(l.language, true) }?.replaceFirstChar { it.titlecase(shownIn) }
}

/** Subtitles' language, and whether a machine made them. */
@Composable
internal fun subtitleName(s: PageSubtitle): String {
    val name = nameOf(s.code, shownIn()) ?: s.name.ifBlank { s.code }
    return if (s.automatic) stringResource(R.string.video_subtitles_automatic, name) else name
}

@Composable
internal fun text(@StringRes id: Int) = stringResource(id)
