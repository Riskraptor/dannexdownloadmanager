package ke.co.kavangi.dannex.video

import java.util.Locale

/** What kind of file a choice becomes. */
enum class Container(val ext: String) { MP4("mp4"), WEBM("webm"), TS("ts"), M4A("m4a"), OPUS("opus"), OGG("ogg"), MP3("mp3"), OTHER("") }

/** One way to save a video: a quality, or its sound alone. */
data class Choice(
    val video: Boolean,
    /** 1080 for 1080p; 0 when the site doesn't say. */
    val lines: Int = 0,
    val fps: Int = 0,
    val hdr: Boolean = false,
    val codec: Codec.Family = Codec.Family.UNKNOWN,
    val container: Container,
    /** The file's ending ([container]'s, or the site's own for a file saved as it is). */
    val ext: String = container.ext,
    /** In bytes; 0: not known. */
    val size: Long = 0,
    /** The size is a guess. */
    val about: Boolean = false,
    /** The stream with the picture (and the sound, when there is no [sound]); the sound's own for a song. */
    val main: PageFormat,
    /** The sound that comes apart from the picture, joined to it at the end. */
    val sound: PageFormat? = null,
    /** This phone's player shows it. */
    val plays: Boolean = true,
    /** Why it can't be saved on the phone. */
    val trouble: Trouble? = null,
    /** Kilobits a second, for a sound. */
    val rate: Int = 0,
    /** Saved as the site has it, byte for byte; else put together at the end (picture and sound, pieces, a sound taken out). */
    val whole: Boolean = false,
) {
    enum class Trouble {
        /** Its picture and its sound are kinds no file on the phone can hold together. */
        CANT_JOIN,
    }

    /** The same quality again, whatever the addresses: what is remembered and ticked. */
    val key get() = if (video) "v$lines${if (hdr) "h" else ""}${if (fps > 31) "f" else ""}" else "a${container.ext}"
}

/** A language the sound comes in. */
data class SoundLanguage(val code: String, val original: Boolean)

/** Everything one video can be saved as. */
data class Offer(
    val videos: List<Choice>,
    val sounds: List<Choice>,
    val subtitles: List<PageSubtitle>,
    val languages: List<SoundLanguage>,
    /** Every stream it has is encrypted with a protection system. */
    val protectedMedia: Boolean,
) {
    val empty get() = videos.isEmpty() && sounds.isEmpty()

    /** The best choice at most [lines] high (0: the best there is), one the phone plays first. */
    fun at(lines: Int): Choice? {
        val fine = videos.filter { it.trouble == null && !it.hdr }.ifEmpty { videos.filter { it.trouble == null } }
        if (fine.isEmpty()) return null
        val under = if (lines <= 0) fine else fine.filter { it.lines <= lines }
        return under.firstOrNull { it.plays } ?: under.firstOrNull() ?: fine.last()
    }
}

/**
 * A page's streams made into the rows a person chooses from, as the desktop's Download video
 * window does (`crates/tools/src/resolve/offer.rs`): one row for each height, best first, each
 * the stream that saves and plays best on this phone; then the sound alone.
 */
object Offers {
    /**
     * [plays]: whether this phone's player shows a picture of that kind at that size.
     * [language]: the sound's language asked for; null: the original's.
     */
    fun of(video: PageVideo, phone: Locale = Locale.getDefault(), language: String? = null, plays: (Codec.Family, Int, Int, Boolean) -> Boolean = { _, _, _, _ -> true }): Offer {
        val open = video.formats.filter { !it.protectedMedia }
        val protectedMedia = open.isEmpty() && video.formats.isNotEmpty()
        val languages = languages(open)
        val spoken = language ?: languages.firstOrNull { it.original }?.code
        // Sounds best first: the site lists its streams worst to best.
        val sounds = open.filter { !it.hasPicture && it.hasSound }.reversed()
            .let { all -> if (spoken == null || all.none { it.language == spoken }) all else all.filter { it.language == spoken } }
        val pictures = open.filter { it.hasPicture && !isSound(it) }
            .let { all -> if (spoken == null) all else all.filter { it.language == null || it.language == spoken || !it.hasSound || it.sound == Codec.Unknown }.ifEmpty { all } }

        val rows = mutableListOf<Choice>()
        for ((_, group) in pictures.groupBy { it.lines to it.hdr }) {
            val best = group.mapIndexed { i, f -> row(video, f, sounds, plays) to i }
                .sortedWith(compareByDescending<Pair<Choice, Int>> { score(it.first) }.thenByDescending { it.second })
                .first().first
            rows += best
        }
        // A picture the site gives no height for is kept only when nothing else is there.
        val known = rows.filter { it.lines > 0 }
        val videos = (known.ifEmpty { rows }).sortedWith(compareByDescending<Choice> { it.lines }.thenBy { it.hdr })
            // HDR this phone can't show is no choice but a darker picture.
            .filter { !it.hdr || it.plays || known.none { k -> !k.hdr } }

        return Offer(videos, soundRows(video, sounds, pictures), subtitles(video, phone), languages, protectedMedia)
    }

    /** A stream told to be without a picture only by its file type (`.mp3`, `.m4a`). */
    private fun isSound(f: PageFormat) = f.picture == Codec.Unknown && f.height == 0 && f.ext?.lowercase() in SOUND_EXT

    private val SOUND_EXT = setOf("mp3", "m4a", "aac", "opus", "ogg", "oga", "flac", "wav", "weba", "wma")

    private fun row(video: PageVideo, f: PageFormat, sounds: List<PageFormat>, plays: (Codec.Family, Int, Int, Boolean) -> Boolean): Choice {
        val family = f.picture.family
        val apart = if (f.hasSound) null else soundFor(family, sounds)
        val container = when {
            apart != null -> joined(family, apart.sound.family) ?: Container.OTHER
            f.file -> containerOf(f.ext)
            f.hasSound && f.sound is Codec.Named -> joined(family, f.sound.family) ?: if (f.hls) Container.TS else Container.OTHER
            // Pieces whose sound isn't told: found out when they are put together.
            family == Codec.Family.VP9 || family == Codec.Family.VP8 -> Container.WEBM
            else -> Container.MP4
        }
        val exact = f.size > 0 && (apart == null || apart.size > 0) && f.file
        val size = f.about(video.seconds).let { a -> if (a <= 0) 0 else a + (apart?.about(video.seconds) ?: 0) }
        return Choice(
            video = true, lines = f.lines, fps = Math.round(f.fps).toInt(), hdr = f.hdr, codec = family, container = container,
            ext = if (container == Container.OTHER) f.ext?.lowercase() ?: "mp4" else container.ext, size = size, about = !exact, main = f, sound = apart,
            plays = plays(family, f.width, f.height, f.hdr),
            trouble = if (container == Container.OTHER && (apart != null || !f.file)) Choice.Trouble.CANT_JOIN else null,
            whole = apart == null && f.file,
        )
    }

    /** The sound that goes with a picture of kind [picture]: one its file holds, stereo first. */
    private fun soundFor(picture: Codec.Family, sounds: List<PageFormat>): PageFormat? {
        if (sounds.isEmpty()) return null
        val wanted = when (picture) {
            Codec.Family.VP9, Codec.Family.VP8 -> listOf(Codec.Family.OPUS, Codec.Family.VORBIS, Codec.Family.AAC)
            else -> listOf(Codec.Family.AAC, Codec.Family.OPUS, Codec.Family.VORBIS)
        }
        fun pick(all: List<PageFormat>) = all.firstOrNull { it.file && it.channels <= 2 } ?: all.firstOrNull { it.channels <= 2 } ?: all.firstOrNull { it.file } ?: all.firstOrNull()
        for (w in wanted) pick(sounds.filter { it.sound.family == w })?.let { return it }
        // A kind not told: the file type says enough (`.m4a` is AAC, `.webm` Opus).
        pick(sounds.filter { it.sound.family == Codec.Family.UNKNOWN })?.let { return it }
        return pick(sounds)
    }

    /** The file a picture and a sound fit in together without changing either; null: none DDM writes. */
    fun joined(picture: Codec.Family, sound: Codec.Family): Container? {
        val web = sound == Codec.Family.OPUS || sound == Codec.Family.VORBIS
        val known = sound == Codec.Family.AAC || web || sound == Codec.Family.UNKNOWN
        return when (picture) {
            Codec.Family.VP9 -> if (web) Container.WEBM else if (known) Container.MP4 else null
            Codec.Family.VP8 -> if (web || sound == Codec.Family.UNKNOWN) Container.WEBM else null
            Codec.Family.H264, Codec.Family.H265, Codec.Family.AV1, Codec.Family.DOLBY_VISION, Codec.Family.MPEG4, Codec.Family.UNKNOWN -> if (known) Container.MP4 else null
            else -> null
        }
    }

    fun containerOf(ext: String?): Container = when (ext?.lowercase()) {
        "mp4", "m4v" -> Container.MP4
        "webm" -> Container.WEBM
        "ts" -> Container.TS
        "m4a" -> Container.M4A
        "opus" -> Container.OPUS
        "ogg", "oga" -> Container.OGG
        "mp3" -> Container.MP3
        else -> Container.OTHER
    }

    /** How good a row is beside the others of its height: it can be saved, it plays, it is one file, then its kind. */
    private fun score(c: Choice): Int {
        var s = 0
        if (c.trouble == null) s += 10_000
        if (c.plays) s += 4_000
        if (c.main.file) s += 2_000 else if (c.main.dash) s += 1_000
        s += when (c.codec) {
            Codec.Family.H264 -> 500
            Codec.Family.VP9 -> 400
            Codec.Family.H265 -> 350
            Codec.Family.AV1 -> 300
            Codec.Family.UNKNOWN -> 250
            else -> 100
        }
        if (c.fps > 31) s += 600
        // Nothing to put together: done sooner, with half the room.
        if (c.sound == null && c.main.hasSound) s += 50
        return s
    }

    private fun soundRows(video: PageVideo, sounds: List<PageFormat>, pictures: List<PageFormat>): List<Choice> {
        val rows = mutableListOf<Choice>()
        fun add(family: Codec.Family, container: Container) {
            val f = sounds.filter { it.sound.family == family }.let { all -> all.firstOrNull { it.file && it.channels <= 2 } ?: all.firstOrNull { it.channels <= 2 } ?: all.firstOrNull() } ?: return
            rows += sound(video, f, container)
        }
        add(Codec.Family.AAC, Container.M4A)
        add(Codec.Family.OPUS, Container.OPUS)
        // Sounds of other kinds, as the site has them (an MP3, a FLAC): files only.
        val rest = sounds.filter { f -> f.file && f.sound.family.let { it != Codec.Family.AAC && it != Codec.Family.OPUS } && f.ext?.lowercase() in SOUND_EXT }
        rest.distinctBy { it.ext?.lowercase() }.forEach { f -> rows += sound(video, f, containerOf(f.ext), whole = true) }
        val bare = video.formats.filter { !it.protectedMedia && isSound(it) && it.file && it.sound == Codec.Unknown }.reversed().distinctBy { it.ext?.lowercase() }
        bare.filter { b -> rows.none { it.ext == b.ext?.lowercase() } }.forEach { f -> rows += sound(video, f, containerOf(f.ext), whole = true) }
        if (rows.isEmpty()) {
            // Only streams with a picture: the sound is taken out of the smallest whose sound can stand alone.
            val from = pictures.filter { it.hasSound && it.sound.family in setOf(Codec.Family.AAC, Codec.Family.OPUS) }.minByOrNull { it.about(video.seconds).let { s -> if (s <= 0) Long.MAX_VALUE else s } }
            if (from != null) {
                val container = if (from.sound.family == Codec.Family.AAC) Container.M4A else Container.OPUS
                rows += Choice(video = false, codec = from.sound.family, container = container, main = from, about = true, size = (video.seconds * 128 * 125).toLong())
            }
        }
        return rows
    }

    private fun sound(video: PageVideo, f: PageFormat, container: Container, whole: Boolean = false) = Choice(
        video = false, codec = f.sound.family, container = container, ext = if (container == Container.OTHER) f.ext?.lowercase() ?: "m4a" else container.ext,
        size = f.about(video.seconds), about = f.size <= 0, main = f, rate = Math.round(f.rate).toInt(), whole = whole,
    )

    private fun languages(formats: List<PageFormat>): List<SoundLanguage> {
        val all = formats.filter { it.language != null && it.hasSound }
        val codes = all.map { it.language!! }.distinct()
        if (codes.size < 2) return emptyList()
        val top = all.maxOf { it.languageRank }
        val original = all.lastOrNull { it.languageRank == top }?.language
        return codes.map { SoundLanguage(it, it == original) }.sortedWith(compareByDescending<SoundLanguage> { it.original }.thenBy { it.code })
    }

    /**
     * The subtitles worth showing: every one people wrote; of the automatic ones the original's,
     * the spoken language's, the phone's and English, never a site's machine translations into a
     * hundred languages.
     */
    private fun subtitles(video: PageVideo, phone: Locale): List<PageSubtitle> {
        val written = video.subtitles.filter { !it.automatic }
        val mine = setOfNotNull(phone.language.lowercase().takeIf { it.isNotEmpty() }, "en", video.language?.substringBefore('-')?.lowercase())
        val automatic = video.subtitles.filter { it.automatic }.mapNotNull { s ->
            val files = s.files.filter { "tlang=" !in it.url }
            val code = s.code.lowercase()
            val near = code.endsWith("-orig") || code.substringBefore('-') in mine
            if (files.isEmpty() || !near || written.any { it.code.equals(s.code, true) }) null else s.copy(files = files)
        }.let { all ->
            // "English (Original)" and "English" are the same words.
            all.filter { s -> s.code.endsWith("-orig", true) || all.none { it.code.equals("${s.code}-orig", true) } }
        }
        return written.sortedBy { it.name.lowercase() } + automatic.sortedBy { it.name.lowercase() }
    }
}
