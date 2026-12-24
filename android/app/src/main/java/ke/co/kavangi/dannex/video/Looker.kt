package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.core.SiteCookies
import ke.co.kavangi.dannex.downloads.Calls
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.OkHttpClient
import java.io.File
import java.io.IOException

/** What finds the videos behind an address. */
interface Looker {
    /** [page] (or [media], found in it) looked at; of a list, entries [from] to [to]. [LookFailed] when there is nothing. */
    suspend fun look(page: PageRef, media: PageMedia? = null, from: Int = 1, to: Int = Asks.PAGE): PageAnswer
}

/** Pages through the page reader ([Tools]); streams and files found in a page by DDM itself. */
class PhoneLooker(private val tools: Tools, private val http: OkHttpClient, private val userAgent: () -> String) : Looker {
    override suspend fun look(page: PageRef, media: PageMedia?, from: Int, to: Int): PageAnswer {
        if (!Address.valid(media?.url ?: page.url)) throw LookFailed(Why.NONE)
        val stream = media ?: Streams.found(page.url)
        if (stream != null) return PageAnswer.One(Streams.look(http, userAgent(), page, stream))
        tools.ready()
        return try {
            read(page, from, to)
        } catch (e: LookFailed) {
            if (e.why != Why.TOOLS) throw e
            // It didn't start: its files may have been cut short (the phone went off while they were written).
            tools.afresh()
            tools.ready()
            read(page, from, to)
        }
    }

    /** Signed in, some sites give a page without its streams: then looked at as anybody sees it. */
    private suspend fun read(page: PageRef, from: Int, to: Int): PageAnswer = try {
        ask(page, from, to)
    } catch (e: LookFailed) {
        if (e.why != Why.NONE || page.cookies == null) throw e
        try {
            ask(page.copy(cookies = null), from, to)
        } catch (_: LookFailed) {
            throw e
        }
    }

    private suspend fun ask(page: PageRef, from: Int, to: Int): PageAnswer = withContext(Dispatchers.IO) {
        val jar = page.cookies?.let { Asks.cookieFile(page.url, it) }?.let(tools.cookies::lend)
        try {
            val args = Asks.look(
                page.url, tools.js, jar?.path, page.userAgent.takeIf { jar != null }, page.referer,
                if (page.privately) null else File(tools.home.cache, "reader").path, from, to,
            )
            val ran = tools.run(args)
            if (ran.tooLong) throw LookFailed(Why.SLOW)
            // A list with a few entries that failed still says the others.
            val answer = PageReading.read(String(ran.out, Charsets.UTF_8), page.url)
            if (answer != null && !ran.tooMuch && has(answer)) return@withContext answer
            throw if (ran.err.isBlank() && answer != null) LookFailed(Why.NONE) else Failures.of(ran.err)
        } finally {
            jar?.let(tools.cookies::back)
        }
    }

    private fun has(a: PageAnswer) = when (a) {
        is PageAnswer.One -> a.video.formats.isNotEmpty()
        is PageAnswer.Several -> a.videos.any { it.formats.isNotEmpty() }
        is PageAnswer.Many -> a.list.entries.isNotEmpty()
    }
}

/** Streams' lists and files found in a page (by the browser, or pasted), read without the page reader. */
object Streams {
    private const val LIST_MAX = 16 * 1024 * 1024
    private const val LIST_MS = 45_000L

    /** [url] itself as a stream, when that is what its path names. */
    fun found(url: String): PageMedia? {
        val path = url.substringBefore('#').substringBefore('?').lowercase()
        return if (path.endsWith(".m3u8") || path.endsWith(".mpd")) PageMedia(url, PageMedia.Kind.STREAM) else null
    }

    fun asking(userAgent: String, page: PageRef, media: PageMedia) = Asking(
        page.userAgent ?: userAgent, media.headers, page.cookies?.takeIf { SiteCookies.goWith(page.url, media.url) },
        Referers.of(page.url.takeIf { it != media.url } ?: page.referer, media.url), media.url,
    )

    suspend fun look(http: OkHttpClient, userAgent: String, page: PageRef, media: PageMedia): PageVideo {
        val title = (media.title ?: page.title)?.trim()?.takeIf { it.isNotEmpty() } ?: name(media.url)
        val site = Address.host(page.url)?.removePrefix("www.") ?: page.url
        val asking = asking(userAgent, page, media)
        val headers = asking.headers + ("User-Agent" to asking.userAgent) + (asking.referer?.let { mapOf("Referer" to it) } ?: emptyMap())
        val base = PageVideo(id = null, title = title, page = page.url, site = site, found = media)
        if (media.kind != PageMedia.Kind.STREAM) {
            val sound = media.kind == PageMedia.Kind.AUDIO
            val ext = ke.co.kavangi.dannex.naming.Types.extOf(name(media.url)) ?: media.mime?.let { ke.co.kavangi.dannex.naming.Types.extOfType(it) } ?: if (sound) "mp3" else "mp4"
            val f = PageFormat("file", media.url, ext, media.url.substringBefore(':').lowercase(), picture = if (sound) Codec.None else Codec.Unknown, size = media.size.coerceAtLeast(0), headers = headers, cookies = asking.cookies)
            return base.copy(formats = listOf(f))
        }
        val text = text(http, asking, media.url)
        return read(base, text, media.url, headers, asking.cookies) { url -> text(http, asking, url) } ?: throw LookFailed(Why.NONE)
    }

    /** The list at [url], as text. */
    suspend fun text(http: OkHttpClient, asking: Asking, url: String, max: Int = LIST_MAX): String = withTimeoutOrNull(LIST_MS) {
        withContext(Dispatchers.IO) {
            val calls = Calls()
            calls.during {
                try {
                    calls.answer(http.newCall(asking.request(url))).use { res ->
                        when {
                            res.code == 401 || res.code == 403 -> throw Refused(res.code)
                            res.code == 404 || res.code == 410 -> throw Refused(res.code)
                            !res.isSuccessful -> throw IOException("HTTP ${res.code}")
                        }
                        String(Pieces.readAtMost(res, max), Charsets.UTF_8)
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: IllegalArgumentException) {
                    throw IOException("not an address", e)
                }
            }
        }
    } ?: throw IOException("the list didn't come in time")

    /** A list's [text] as a video with its qualities; null when it is none. [fetch] reads one of its own lists (for its length). */
    suspend fun read(base: PageVideo, text: String, url: String, headers: Map<String, String>, cookies: String?, fetch: suspend (String) -> String): PageVideo? {
        Hls.read(text, url)?.let { hls ->
            return when (hls) {
                is HlsList.Protected -> throw LookFailed(Why.PROTECTED)
                is HlsList.Media -> {
                    if (hls.list.pieces.isEmpty() && !hls.list.live) return null
                    base.copy(live = hls.list.live, seconds = if (hls.list.live) 0.0 else hls.list.ms / 1000.0, formats = listOf(PageFormat("stream", url, "mp4", "m3u8", headers = headers, cookies = cookies)))
                }
                is HlsList.Master -> master(base, hls, headers, cookies, fetch)
            }
        }
        return when (val dash = Dash.read(text, url)) {
            null -> null
            is DashList.Protected -> throw LookFailed(Why.PROTECTED)
            is DashList.Streams -> {
                // A broadcast that goes on in this form changes as it is read: not recorded.
                if (dash.live) throw LookFailed(Why.OTHER, null)
                base.copy(seconds = dash.ms / 1000.0, formats = (dash.sounds.map { format(it, false) } + dash.pictures.map { format(it, true) }).map { it.copy(headers = headers, cookies = cookies) })
            }
        }
    }

    private suspend fun master(base: PageVideo, m: HlsList.Master, headers: Map<String, String>, cookies: String?, fetch: suspend (String) -> String): PageVideo {
        if (m.variants.isEmpty()) throw LookFailed(if (m.protectedMedia) Why.PROTECTED else Why.NONE)
        // How long it plays, and whether it goes on, is said in its qualities' own lists only.
        val first = Hls.read(fetch(m.variants.last().url), m.variants.last().url)
        if (first is HlsList.Protected) throw LookFailed(Why.PROTECTED)
        val list = (first as? HlsList.Media)?.list
        val soundCodec = m.variants.flatMap { it.codecs }.firstOrNull { isSound(it) } ?: "mp4a.40.2"
        val sounds = m.sounds.distinctBy { it.url }.mapIndexed { i, r ->
            PageFormat(
                "sound-$i-${r.language.orEmpty()}", r.url!!, "m4a", "m3u8", picture = Codec.None, sound = Codec.Named(soundCodec), rate = 128.0, channels = r.channels,
                language = r.language ?: r.name.ifEmpty { null }, languageRank = if (r.original) 10 else 0, headers = headers, cookies = cookies,
            )
        }
        val pictures = m.variants.map { v ->
            val codec = v.codecs.firstOrNull { !isSound(it) && Codec.Family.of(it) != Codec.Family.UNKNOWN }
            val heard = v.codecs.firstOrNull { isSound(it) }
            val bare = v.codecs.isNotEmpty() && codec == null && v.height == 0
            PageFormat(
                "v${v.height}-${v.rate / 1000}", v.url, "mp4", "m3u8", v.width, v.height, v.fps, picture = if (bare) Codec.None else codec?.let { Codec.Named(it) } ?: Codec.Unknown,
                sound = if (v.sound != null) Codec.None else heard?.let { Codec.Named(it) } ?: if (v.codecs.isEmpty()) Codec.Unknown else Codec.None,
                rate = v.rate / 1000.0, hdr = v.hdr, headers = headers, cookies = cookies,
            )
        }
        val subtitles = m.subtitles.filter { it.url != null }.map { r ->
            PageSubtitle(r.language ?: r.name.ifEmpty { "und" }, r.name.ifEmpty { r.language ?: "" }, false, listOf(PageSubtitle.File("vtt", r.url!!, "m3u8", headers)))
        }
        return base.copy(live = list?.live == true, seconds = if (list == null || list.live) 0.0 else list.ms / 1000.0, formats = sounds + pictures, subtitles = subtitles)
    }

    private fun format(s: DashStream, picture: Boolean): PageFormat {
        val codec = s.codecs?.split(',')?.map { it.trim() }?.firstOrNull()?.takeIf { it.isNotEmpty() }
        val other = s.codecs?.split(',')?.map { it.trim() }?.firstOrNull { isSound(it) }
        val ext = if (s.mime.endsWith("webm")) "webm" else if (picture) "mp4" else "m4a"
        val named: Codec = codec?.let { Codec.Named(it) } ?: Codec.Unknown
        val file = s.file
        val fragments = if (file != null) emptyList() else s.list.starts.map { Fragment(it.url, it.from, it.to) } + s.list.pieces.map { Fragment(it.url, it.from, it.to, it.ms / 1000.0) }
        return PageFormat(
            "d-${s.id.ifEmpty { "${s.height}-${s.rate}" }}", file ?: s.list.pieces.firstOrNull()?.url.orEmpty(), ext, if (file != null) file.substringBefore(':') else "http_dash_segments",
            s.width, s.height, s.fps, picture = if (picture) named else Codec.None, sound = if (!picture) named else other?.let { Codec.Named(it) } ?: Codec.None,
            rate = s.rate / 1000.0, language = s.language, fragments = fragments,
        )
    }

    private fun isSound(codec: String) = Codec.Family.of(codec) in setOf(Codec.Family.AAC, Codec.Family.OPUS, Codec.Family.VORBIS, Codec.Family.MP3, Codec.Family.AC3, Codec.Family.EAC3, Codec.Family.DTS, Codec.Family.FLAC)

    private fun name(url: String) = ke.co.kavangi.dannex.naming.Naming.fileName(null, url)
}
