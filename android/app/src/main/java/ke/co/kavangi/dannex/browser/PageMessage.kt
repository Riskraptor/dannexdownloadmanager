package ke.co.kavangi.dannex.browser

import ke.co.kavangi.dannex.video.PageMedia
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

/**
 * What Dannex's script in a page tells the app (res/raw/browser_page.js). A page could write the
 * same messages itself: they are read as a stranger's words, within limits, and none of them can
 * make the app do more than list an address or colour the page it came from.
 */
sealed interface PageMessage {
    /** The script began in a frame at [url]: what to hide there? */
    data class Start(val url: String) : PageMessage

    /** Classes and ids seen in the frame at [url], one a line. */
    data class Names(val url: String, val classes: String, val ids: String) : PageMessage
    data class Found(val seen: List<Seen>) : PageMessage

    /** A player asked for the keys of protected video. */
    data object Locked : PageMessage

    /** A player gets its video in pieces. */
    data object Pieces : PageMessage

    /** The name the page gives the file at [url], which it made itself. */
    data class Name(val url: String, val name: String) : PageMessage

    /** A file the page made is ready to be given, [bytes] large ([key]: what the app asked for it with). */
    data class Size(val key: String, val bytes: Long) : PageMessage

    /** A piece of it, sent because the app asked for one. */
    data class Piece(val key: String, val data: String, val last: Boolean) : PageMessage
    data class Broken(val key: String) : PageMessage

    companion object {
        const val MAX = 2 * 1024 * 1024
        private const val MAX_FOUND = 400

        /** Whether [text] is a [Name], as the script writes one; without reading a long one through. */
        fun names(text: String): Boolean = text.startsWith("""{"t":"name",""")

        fun read(text: String?): PageMessage? {
            if (text == null || text.length > MAX) return null
            val o = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: return null
            fun str(k: String, max: Int = PageFinds.MAX_URL) = (o[k] as? JsonPrimitive)?.contentOrNull?.takeIf { it.length <= max }
            return when (str("t")) {
                "start" -> Start(str("u") ?: return null)
                "names" -> Names(str("u") ?: return null, str("c", MAX).orEmpty(), str("i", MAX).orEmpty())
                "found" -> Found((o["list"] as? JsonArray).orEmpty().take(MAX_FOUND).mapNotNull { seen(it as? JsonObject) })
                "locked" -> Locked
                "pieces" -> Pieces
                "name" -> Name(str("u") ?: return null, str("n").orEmpty().take(200))
                "piece" -> Piece(str("k", 64) ?: return null, str("d", MAX).orEmpty(), (o["e"] as? JsonPrimitive)?.booleanOrNull ?: false)
                "size" -> Size(str("k", 64) ?: return null, (o["z"] as? JsonPrimitive)?.longOrNull?.takeIf { it >= 0 } ?: return null)
                "broken" -> Broken(str("k", 64) ?: return null)
                else -> null
            }
        }

        private fun seen(o: JsonObject?): Seen? {
            if (o == null) return null
            fun str(k: String) = (o[k] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
            fun num(k: String, max: Int) = (o[k] as? JsonPrimitive)?.intOrNull?.takeIf { it in 1..max }
            return Seen(
                url = str("u")?.takeIf { it.length <= PageFinds.MAX_URL } ?: return null,
                playing = (o["p"] as? JsonPrimitive)?.booleanOrNull ?: false,
                mime = str("m")?.take(100),
                title = str("n")?.take(200),
                seconds = num("d", 7 * 86_400),
                height = num("h", 10_000),
                poster = str("i"),
                kind = when (str("k")) {
                    "video" -> PageMedia.Kind.VIDEO
                    "audio" -> PageMedia.Kind.AUDIO
                    "subtitles" -> PageMedia.Kind.SUBTITLES
                    "image" -> PageMedia.Kind.IMAGE
                    "file" -> PageMedia.Kind.FILE
                    else -> null
                },
            )
        }
    }
}

/** What the app says to its script in a page, and scripts run once when the person asks for something. */
object PageScripts {
    /** The page's pictures worth saving, as the `found` list of [PageMessage]. */
    const val PICTURES = """(function(){var s=new Set(),l=[];
function add(u,h,n){try{u=new URL(u,document.baseURI).href}catch(e){return}if(!/^https?:/.test(u)||s.has(u)||l.length>=300)return;s.add(u);l.push({u:u,k:"image",h:h,n:n.slice(0,200)})}
document.querySelectorAll("img").forEach(function(i){var w=i.naturalWidth,h=i.naturalHeight;if(w<120||h<120)return;
var b=i.currentSrc||i.src,m=0;(i.srcset||"").split(/,\s+/).forEach(function(p){var q=p.trim().split(/\s+/),x=parseFloat(q[1])||0;if(q[0]&&x>m){m=x;b=q[0]}});
var a=i.closest("a[href]");if(a&&/\.(jpe?g|png|gif|webp|avif)$/i.test(a.pathname))b=a.href;add(b,h,i.alt||i.title||"")});
document.querySelectorAll("meta[property='og:image']").forEach(function(m){add(m.content,0,document.title)});
return JSON.stringify({t:"found",list:l})})()"""

    /** Asks for the file at [url], which the page made itself: its size, then piece after piece as [next] asks for them. */
    fun give(url: String, key: String): String = word("give", key) { put("u", url) }
    fun next(key: String): String = word("next", key)

    /** Not wanted: the page may forget it. */
    fun drop(key: String): String = word("drop", key)

    private fun word(t: String, key: String, more: JsonObjectBuilder.() -> Unit = {}): String = buildJsonObject {
        put("t", t)
        put("k", key)
        more()
    }.toString()
}
