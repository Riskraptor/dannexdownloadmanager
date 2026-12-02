package ke.co.kavangi.dannex.remote

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.buildJsonObject
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Torrent search through a paired DDM's index (`GET /api/search`, `GET /api/search/{infohash}`,
 * `POST /api/search/now`; android/HANDOFF.md). The answers are read leniently (a field's other
 * usual names taken too), so small differences in the desktop's shapes don't break the list.
 */
data class Hit(
    val hash: String,
    val name: String,
    val size: Long,
    val seeders: Int,
    val leechers: Int,
    /** When it was added to the index, as the desktop words it (a date or seconds). */
    val added: String?,
    val type: String?,
    val magnet: String?,
    val files: Int?,
    val source: String?,
)

data class SearchPage(val hits: List<Hit>, val page: Int, val pages: Int, val total: Int)

data class HitDetail(val hit: Hit, val files: List<Pair<String, Long>>, val trackers: List<String>, val description: String?)

/** What a search asks: words, kind, sizes in bytes, order, page (1 first). */
data class SearchQuery(
    val q: String,
    val type: String = "",
    val min: Long? = null,
    val max: Long? = null,
    val sort: String = "seeders",
    val page: Int = 1,
)

object SearchParse {
    private fun JsonObject.str(vararg keys: String): String? =
        keys.firstNotNullOfOrNull { (this[it] as? JsonPrimitive)?.contentOrNull?.takeIf { s -> s.isNotBlank() } }

    private fun JsonObject.num(vararg keys: String): Long? =
        keys.firstNotNullOfOrNull { (this[it] as? JsonPrimitive)?.let { p -> p.longOrNull ?: p.contentOrNull?.toDoubleOrNull()?.toLong() } }

    fun hit(o: JsonObject): Hit? {
        val hash = o.str("infohash", "info_hash", "hash", "btih")?.lowercase() ?: return null
        val files = o["files"]
        return Hit(
            hash = hash,
            name = o.str("name", "title") ?: hash,
            size = o.num("size", "bytes", "length") ?: -1,
            seeders = (o.num("seeders", "seeds", "seed") ?: 0).toInt(),
            leechers = (o.num("leechers", "peers", "leech") ?: 0).toInt(),
            added = o.str("added", "date", "uploaded", "created"),
            type = o.str("type", "kind", "category"),
            magnet = o.str("magnet", "magnet_uri", "link")?.takeIf { it.startsWith("magnet:", true) },
            files = (files as? JsonPrimitive)?.longOrNull?.toInt() ?: (files as? JsonArray)?.size ?: o.num("file_count", "num_files")?.toInt(),
            source = o.str("source", "site", "from"),
        )
    }

    fun page(e: JsonElement): SearchPage {
        val o = e as? JsonObject
        val list = (o?.get("results") ?: o?.get("hits") ?: o?.get("items") ?: e) as? JsonArray ?: JsonArray(emptyList())
        val hits = list.mapNotNull { (it as? JsonObject)?.let(::hit) }
        val page = o?.num("page")?.toInt() ?: 1
        val total = o?.num("total", "count")?.toInt() ?: hits.size
        val pages = o?.num("pages", "page_count")?.toInt() ?: if (o?.get("more")?.let { (it as? JsonPrimitive)?.booleanOrNull } == true) page + 1 else page
        return SearchPage(hits, page, pages.coerceAtLeast(page), total)
    }

    fun detail(e: JsonElement): HitDetail? {
        val o = e as? JsonObject ?: return null
        val hit = hit(o) ?: return null
        val files = (o["files"] as? JsonArray)?.mapNotNull { f ->
            when (f) {
                is JsonObject -> (f.str("path", "name") ?: return@mapNotNull null) to (f.num("size", "length") ?: -1)
                is JsonPrimitive -> (f.contentOrNull ?: return@mapNotNull null) to -1L
                else -> null
            }
        }.orEmpty()
        val trackers = (o["trackers"] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull }.orEmpty()
        return HitDetail(hit, files, trackers, o.str("description", "comment"))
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
    }.build()
    return when (val r = call(t, "${url.encodedPath}?${url.encodedQuery}", null, JsonElement.serializer(), "GET")) {
        is RemoteResult.Ok -> RemoteResult.Ok(SearchParse.page(r.value))
        is RemoteResult.Err -> r
    }
}

suspend fun RemoteClient.searchDetail(t: Target, hash: String): RemoteResult<HitDetail> =
    when (val r = call(t, "/api/search/$hash", null, JsonElement.serializer(), "GET")) {
        is RemoteResult.Ok -> SearchParse.detail(r.value)?.let { RemoteResult.Ok(it) } ?: RemoteResult.Err(Failure.OTHER, "bad-answer")
        is RemoteResult.Err -> r
    }

/** Ask DDM to search its sources now for [q] (the index answers sooner next time). */
suspend fun RemoteClient.searchNow(t: Target, q: String): RemoteResult<JsonElement> =
    call(t, "/api/search/now", jsonBody(JsonObject.serializer(), buildJsonObject { put("q", q) }), JsonElement.serializer())
