package ke.co.kavangi.dannex.browser

import android.util.Log
import androidx.webkit.WebViewFeature
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.naming.Naming
import ke.co.kavangi.dannex.naming.Types
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageRef
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import okio.ByteString.Companion.decodeBase64
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/** Files pages make themselves, until they are here whole, by the key they were asked for with. */
internal val coming = ConcurrentHashMap<String, MadeFile>()

/** The name the browser goes by in [t] (a download is asked for with the same one). */
internal fun Browser.agentOf(t: Tab): String? = t.web?.settings?.userAgentString

/** [url] as a file to save, with what its site needs to give it again. */
fun Browser.pending(t: Tab, url: String, name: String? = null, mime: String? = null, size: Long = -1, headers: Map<String, String> = emptyMap()): PendingFile {
    val page = t.url.takeIf { Address.isWeb(it) }
    return PendingFile(
        url = url,
        name = Types.typed(name?.let { Naming.sanitize(it) }?.takeIf { it.isNotBlank() } ?: Naming.fileName(null, url), mime),
        size = size, mime = mime, page = page, title = t.title.ifBlank { null },
        cookies = cookies(t, url), userAgent = agentOf(t), headers = headers, isPrivate = t.isPrivate,
    )
}

private fun cookies(t: Tab, url: String): String? = runCatching { Privates.cookies(t.isPrivate)?.getCookie(url) }.getOrNull()?.takeIf { it.isNotBlank() }

/** [t]'s page for the sheet with a video's qualities. */
fun Browser.pageRef(t: Tab, url: String = t.url): PageRef = PageRef(url, t.title.ifBlank { null }, cookies(t, url), agentOf(t), if (url == t.url) null else Referers.of(t.url, url), t.isPrivate)

/**
 * What [t] was going to open is a file: the page it came from stays in the bar, and the person is
 * asked whether to save it. Files a page gives by itself, one after another, are held back with a
 * word of it ([Pushes]): nothing of those is kept.
 */
internal fun Browser.given(t: Tab, url: String, disposition: String?, mime: String?, size: Long) {
    t.records.dropped()
    t.loading = false
    t.progress = 100
    val posted = t.posted == url
    // A window opened only to give the file goes again: the file belongs to the page that opened it.
    val empty = t.fresh
    val from = if (empty) tabs.firstOrNull { it.id == t.parent } ?: t else t
    if (!empty) t.url = t.web?.url?.takeIf { Address.isWeb(it) }.orEmpty()
    val type = mime?.substringBefore(';')?.trim()?.lowercase()?.ifEmpty { null }
    val mine = asks.filter { it is AskSave && it.tab === from }
    val web = Address.isWeb(url)
    // Told twice of the same one: it is asked about already.
    if (!web || mine.none { (it as AskSave).file.url == url }) {
        if (from.pushes.take(now(), from.touchedAt, mine.size)) {
            if (web) {
                val file = pending(from, url, disposition?.let { Naming.dispositionName(it) }, type, if (size > 0) size else -1, t.records.sentFor(url))
                ask(AskSave(from, file.copy(cookies = cookies(t, url), userAgent = agentOf(t), posted = posted)) { from.pushes.refused() })
            } else if (url.startsWith("blob:", ignoreCase = true) || url.startsWith("data:", ignoreCase = true)) {
                make(from, url, type)
            }
        } else {
            from.heldFile = true
        }
    }
    if (empty && from !== t) close(t, quiet = true)
}

/** This page may give several files from now on, until another one opens. */
fun Browser.allowFiles(t: Tab) {
    t.pushes.allow()
    t.heldFile = false
}

/**
 * [t]'s page says what it calls the file it made at [url]. That and the file itself come by two
 * ways, and either may be the first here: the person may have been asked about it already.
 */
internal fun Browser.named(t: Tab, url: String, name: String) {
    if (name.isBlank()) return
    if (asks.none { it is AskSave && it.tab === t && it.calls(url, madeName(name, it.file.mime)) }) t.names[url] = name
}

private fun madeName(given: String?, mime: String?): String =
    Types.typed(given?.let { Naming.sanitize(it) }?.takeIf { it.isNotBlank() } ?: "download", mime)

/** A file [t]'s page made itself: its beginning is taken in while the person is asked about it. */
private fun Browser.make(t: Tab, url: String, mime: String?) {
    val data = url.startsWith("data:", ignoreCase = true)
    val page = if (data) null else t.speaker
    if (!data && page == null) {
        // No way for the page to hand it over: its script isn't there yet, or never will be (an
        // older web view).
        if (has(WebViewFeature.WEB_MESSAGE_LISTENER)) t.web?.evaluateJavascript(Pages.script(context), null)
        Log.i(Browser.TAG, "a page's own file can't be taken in")
        say = Browser.Said(Browser.Said.What.BROKEN_FILE)
        return
    }
    val key = UUID.randomUUID().toString()
    val file = MadeFile(key, File(made, key), t.id, needsPage = !data) { if (data) written(key, url) else main.launch { page?.invoke(PageScripts.next(key)) } }
    val given = t.names.remove(url.take(2_000))
    val type = mime ?: if (data) url.substring(5).substringBefore(',').substringBefore(';').trim().ifEmpty { null } else null
    val ask = AskSave(
        t,
        PendingFile(
            // Its address means nothing once the page is gone; kept so that the list can tell it apart.
            url = if (data) "data:" else url.take(2_000), name = madeName(given, type), mime = type,
            page = t.url.takeIf { Address.isWeb(it) }, title = t.title.ifBlank { null }, isPrivate = t.isPrivate, made = file,
        ),
        nameless = given == null,
    ) {
        t.pushes.refused()
        throwAway(file)
        page?.invoke(PageScripts.drop(key))
    }
    coming[key] = file
    if (t === current && t.web?.parent != null) file.look()
    ask(ask)
    if (data) return file.begins(0)
    page?.invoke(PageScripts.give(url, key))
    main.launch {
        // A page that has gone, or a script of its own in the way: no answer ever comes.
        delay(ANSWER_MS)
        if (file.whole < 0) broken(key)
    }
}

/** The file [key], written out in its own address [url], put in its place. */
private fun Browser.written(key: String, url: String) {
    scope.launch(Dispatchers.IO) {
        val file = coming[key] ?: return@launch
        made.mkdirs()
        // However it is written, a byte takes a letter at least, and three at most.
        val bytes = if (url.length > 3 * MadeFile.HOLD) null else DataUrl.read(url)?.second?.toByteArray()
        if (bytes == null) file.drop() else file.all(bytes)
        coming.remove(key)
    }
}

/** The person looks at [t]: what its page gives may come in. */
internal fun lookedAt(t: Tab) {
    coming.values.filter { it.from == t.id }.forEach { it.look() }
}

private const val ANSWER_MS = 20_000L

/** The page has the file [PageMessage.Size.key] ready, of that size. */
internal fun Browser.begins(m: PageMessage.Size) {
    made.mkdirs()
    coming[m.key]?.begins(m.bytes)
}

internal fun piece(m: PageMessage.Piece) {
    val file = coming[m.key] ?: return
    val bytes = m.data.decodeBase64()?.toByteArray()
    if (bytes == null) file.drop() else file.add(bytes, m.last)
    if (file.state.value.let { it != MadeFile.State.COMING && it != MadeFile.State.WAITING }) coming.remove(m.key)
}

internal fun broken(key: String) {
    coming.remove(key)?.drop()
}

/** [t]'s page is gone, and with it whatever it hadn't given yet. */
internal fun cutOff(t: Tab) {
    coming.values.filter { it.from == t.id && it.needsPage }.forEach { broken(it.key) }
}

/** [t]'s page is still giving a file the person is asked about. */
internal fun giving(t: Tab): Boolean = coming.values.any { it.from == t.id && it.needsPage }

/** Not wanted after all: its bytes go, and no more are taken. */
internal fun throwAway(file: MadeFile) {
    coming.remove(file.key)
    file.drop()
}

// ---- what a page holds ----------------------------------------------------------------------------

/** Asks about the finds of [t]'s page that nothing is known of yet, a few at a time; its list fills in. */
suspend fun Browser.lookAt(t: Tab) {
    val record = t.records.now
    val few = Semaphore(4)
    // What each is asked with is read from the web view here, on the main thread.
    val files = withContext(Dispatchers.Main) {
        record.finds.list().filter { !it.looked && it.kind != PageMedia.Kind.IMAGE && !it.locked }.take(60).map { it to pending(t, it.url, it.name, it.mime, it.size, it.headers) }
    }
    coroutineScope {
        files.map { (f, file) ->
            async(Dispatchers.IO) {
                few.withPermit {
                    val l = look.look(file, f.kind)
                    if (record.finds.learned(FileLook.learned(f, l), l?.stream?.parts.orEmpty())) refresh(t)
                }
            }
        }.awaitAll()
    }
}

/** The page's pictures, listed when the person asks for them. */
fun Browser.listPictures(t: Tab) {
    val record = t.records.now
    t.web?.evaluateJavascript(PageScripts.PICTURES) { answer ->
        scope.launch(Dispatchers.Default) {
            // The answer is the script's text, written as JSON once more.
            val text = runCatching { kotlinx.serialization.json.Json.parseToJsonElement(answer) }.getOrNull()
                ?.let { it as? kotlinx.serialization.json.JsonPrimitive }?.takeIf { it.isString }?.content
            val m = PageMessage.read(text) as? PageMessage.Found ?: return@launch
            var news = false
            for (s in m.seen) if (record.finds.element(s.copy(kind = PageMedia.Kind.IMAGE))) news = true
            withContext(Dispatchers.Main) {
                if (news) tell(t) else say = Browser.Said(Browser.Said.What.NOTHING_THERE)
            }
        }
    } ?: Log.d(Browser.TAG, "no page to look in")
}
