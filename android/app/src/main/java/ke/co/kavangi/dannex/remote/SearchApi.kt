package ke.co.kavangi.dannex.remote

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Torrent search through a paired DDM's index of the public DHT (`GET /api/search`,
 * `GET /api/search/{hash}`, `POST /api/search/now`), in the shapes `docs/automation-api.schema.json`
 * gives them (`SearchAnswer`, `SearchResult`, `SearchDetails`, `SearchNowAnswer`).
 */
data class Hit(
    /** Its info hash, 40 hex digits (lowercase here). */
    val hash: String,
    val name: String,
    val size: Long,
    /** The swarm as the DHT last estimated it; null when never checked. */
    val seeds: Int?,
    val peers: Int?,
    /** When DDM found it, and when its swarm was checked: Unix seconds. */
    val added: Long?,
    val checked: Long?,
    /** One of [Search.KINDS]. */
    val kind: String?,
    val magnet: String,
    /** How many files it has. */
    val files: Int,
)

/**
 * One page of results (50 a page, from 1), and the index's size and whether it is growing:
 * [state] what the computer's look for torrents does (one of [Search.STATES]; empty from an
 * older DDM), [perHour] torrents found an hour lately (0: not known).
 */
data class SearchPage(
    val hits: List<Hit>,
    val page: Int,
    val pages: Int,
    val total: Long,
    val indexed: Long,
    val crawling: Boolean,
    val state: String = "",
    val perHour: Int = 0,
)

data class HitDetail(val hit: Hit, val files: List<Pair<String, Long>>, val trackers: List<String>, val verified: Boolean)

/** What `POST /api/search/now` started: a lookup of one torrent ([hash]), or more crawling for [minutes]. */
data class SearchStarted(val lookup: Boolean, val hash: String?, val minutes: Int?)

/** What a search asks: words (or a magnet link or a hash), kind, sizes in bytes, order, page (1 first). */
data class SearchQuery(
    val q: String,
    val type: String = "",
    val min: Long? = null,
    val max: Long? = null,
    /** One of [Search.SORTS]; a leading `-` reverses it. */
    val sort: String = "relevance",
    val page: Int = 1,
    /**
     * This search's number, higher for each newer one: the computer answers the newest first and
     * a late older one `superseded` (an older DDM ignores it).
     */
    val n: Long? = null,
)

object Search {
    /**
     * A search or a torrent's files answered within this, else the computer counts as not
     * answering (it answers within 5 s, its own wait; the rest is the way there and back, through
     * the tunnel too).
     */
    const val DEADLINE_MS = 10_000L

    /** The computer's answer to a search a newer one replaced before it was asked of the index. */
    const val SUPERSEDED = "superseded"

    val KINDS = listOf("video", "audio", "software", "document", "image", "archive", "other")
    val SORTS = listOf("relevance", "seeds", "added", "size", "name")

    /** `SearchAnswer.state`'s values (`mdm_ipc::api::search::STATES`). */
    val STATES = listOf("crawling", "starting", "waiting-metered", "waiting-plan", "waiting-downloads", "no-network", "off")

    /** A magnet link or a bare info hash (40 hex digits, or 32 base32 letters): looked up at once rather than searched for. */
    fun hashOf(q: String): String? {
        val t = q.trim()
        Regex("""(?i)^[0-9a-f]{40}$""").matchEntire(t)?.let { return it.value.lowercase() }
        Regex("""(?i)xt=urn:btih:([0-9a-f]{40})""").find(t)?.let { return it.groupValues[1].lowercase() }
        val b32 = Regex("""(?i)xt=urn:btih:([a-z2-7]{32})(?:&|$)""").find(t)?.groupValues?.get(1)
            ?: Regex("""(?i)^[a-z2-7]{32}$""").matchEntire(t)?.value
        return b32?.let(::base32Hex)
    }

    /** RFC 4648 base32 (old magnet links' hashes) as hex. */
    private fun base32Hex(s: String): String? {
        var bits = 0L
        var n = 0
        val out = StringBuilder()
        for (c in s.uppercase()) {
            val v = when (c) {
                in 'A'..'Z' -> c - 'A'
                in '2'..'7' -> c - '2' + 26
                else -> return null
            }
            bits = (bits shl 5) or v.toLong()
            n += 5
            if (n >= 8) {
                n -= 8
                out.append("%02x".format(((bits shr n) and 0xff).toInt()))
                bits = bits and ((1L shl n) - 1)
            }
        }
        return out.toString().takeIf { it.length == 40 }
    }
}

object SearchParse {
    private fun JsonObject.str(k: String): String? = (this[k] as? JsonPrimitive)?.contentOrNull
    private fun JsonObject.num(k: String): Long? = (this[k] as? JsonPrimitive)?.let { it.longOrNull ?: it.contentOrNull?.toDoubleOrNull()?.toLong() }

    fun hit(o: JsonObject): Hit? {
        val hash = o.str("hash")?.lowercase()?.takeIf { it.length == 40 } ?: return null
        val name = o.str("name") ?: hash
        return Hit(
            hash = hash,
            name = name,
            size = o.num("size") ?: -1,
            seeds = o.num("seeds")?.toInt(),
            peers = o.num("peers")?.toInt(),
            added = o.num("added"),
            checked = o.num("checked"),
            kind = o.str("kind"),
            magnet = o.str("magnet")?.takeIf { it.startsWith("magnet:", true) }
                ?: "magnet:?xt=urn:btih:$hash&dn=" + java.net.URLEncoder.encode(name, "UTF-8"),
            files = o.num("files")?.toInt() ?: 0,
        )
    }

    fun page(e: JsonElement): SearchPage {
        val o = e as? JsonObject ?: JsonObject(emptyMap())
        val hits = (o["results"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonObject)?.let(::hit) }
        return SearchPage(
            hits = hits,
            page = o.num("page")?.toInt() ?: 1,
            pages = o.num("pages")?.toInt() ?: 1,
            total = o.num("total") ?: hits.size.toLong(),
            indexed = o.num("indexed") ?: 0,
            crawling = (o["crawling"] as? JsonPrimitive)?.booleanOrNull ?: false,
            state = o.str("state").orEmpty(),
            perHour = o.num("per_hour")?.toInt() ?: 0,
        )
    }

    fun detail(e: JsonElement): HitDetail? {
        val o = e as? JsonObject ?: return null
        val hit = (o["torrent"] as? JsonObject)?.let(::hit) ?: return null
        val files = (o["files"] as? JsonArray).orEmpty().mapNotNull { f ->
            val fo = f as? JsonObject ?: return@mapNotNull null
            (fo.str("path") ?: return@mapNotNull null) to (fo.num("size") ?: -1)
        }
        val trackers = (o["trackers"] as? JsonArray).orEmpty().mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
        return HitDetail(hit, files, trackers, (o["verified"] as? JsonPrimitive)?.booleanOrNull ?: false)
    }

    fun started(e: JsonElement): SearchStarted {
        val o = e as? JsonObject ?: JsonObject(emptyMap())
        return SearchStarted(o.str("started") == "lookup", o.str("hash")?.lowercase(), o.num("minutes")?.toInt())
    }
}

suspend fun RemoteClient.search(t: Target, query: SearchQuery): RemoteResult<SearchPage> {
    val url = "${t.baseUrl}/api/search".toHttpUrlOrNull()!!.newBuilder().apply {
        addQueryParameter("q", query.q)
        if (query.type.isNotEmpty()) addQueryParameter("type", query.type)
        query.min?.let { addQueryParameter("min", it.toString()) }
        query.max?.let { addQueryParameter("max", it.toString()) }
        addQueryParameter("sort", query.sort)
        addQueryParameter("page", query.page.toString())
        query.n?.let { addQueryParameter("n", it.toString()) }
    }.build()
    val path = "${url.encodedPath}?${url.encodedQuery}"
    return when (val r = call(t, path, null, JsonElement.serializer(), "GET", deadlineMs = Search.DEADLINE_MS)) {
        is RemoteResult.Ok -> RemoteResult.Ok(SearchParse.page(r.value))
        is RemoteResult.Err -> r
    }
}

/** One torrent: its files and trackers. Err `not-found`, or `looking` while DDM looks it up. */
suspend fun RemoteClient.searchDetail(t: Target, hash: String): RemoteResult<HitDetail> =
    when (val r = call(t, "/api/search/$hash", null, JsonElement.serializer(), "GET", deadlineMs = Search.DEADLINE_MS)) {
        is RemoteResult.Ok -> SearchParse.detail(r.value)?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
        is RemoteResult.Err -> r
    }

/**
 * Ask the computer to turn torrent search on (`POST /api/search/ask-on`): it asks the person on
 * its screen, the phone never turns it on itself. Ok `asked`, or `already-on`.
 */
suspend fun RemoteClient.searchAskOn(t: Target): RemoteResult<String> =
    when (val r = call(t, "/api/search/ask-on", jsonBody(JsonObject.serializer(), buildJsonObject { }), JsonElement.serializer())) {
        is RemoteResult.Ok -> RemoteResult.Ok(((r.value as? JsonObject)?.get("started") as? JsonPrimitive)?.contentOrNull ?: "asked")
        is RemoteResult.Err -> r
    }

/** A magnet link or a hash: looked up on the DHT now; words: DDM crawls harder for a while. */
suspend fun RemoteClient.searchNow(t: Target, q: String): RemoteResult<SearchStarted> =
    when (val r = call(t, "/api/search/now", jsonBody(JsonObject.serializer(), buildJsonObject { put("q", q) }), JsonElement.serializer())) {
        is RemoteResult.Ok -> RemoteResult.Ok(SearchParse.started(r.value))
        is RemoteResult.Err -> r
    }
