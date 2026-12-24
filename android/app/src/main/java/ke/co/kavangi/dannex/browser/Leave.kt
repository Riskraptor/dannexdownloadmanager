package ke.co.kavangi.dannex.browser

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import ke.co.kavangi.dannex.naming.Links
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** A tab for the window [from]'s page opens; it has no page of its own until its first one comes. */
internal fun Browser.window(from: Tab): Tab? {
    val t = blank(from.isPrivate, from.id)
    t.fresh = true
    if (web(t) == null) {
        close(t, quiet = true)
        return null
    }
    select(t)
    return t
}

/** A page begins in [t]: what was asked about the one before is over. */
internal fun Browser.started(t: Tab) {
    asks.filter { it.tab === t && (it is AskUse || it is AskPage || it is AskLeave || it is AskHeld) }.forEach(::dismiss)
    write()
}

/** A page opened, for the history (never of a private tab, nor with history off). */
internal fun Browser.visited(t: Tab, url: String) {
    if (t.isPrivate || !settings.flow.value.history || url.length > TabStore.MAX_URL) return
    val at = System.currentTimeMillis()
    scope.launch(Dispatchers.IO) { db.history().visit(url, "", figures.dayOf(at), at) }
}

internal fun Browser.titled(t: Tab) {
    write()
    if (t.isPrivate || !settings.flow.value.history || t.title.isEmpty() || t.url.length > TabStore.MAX_URL) return
    val url = t.url
    val title = t.title
    scope.launch(Dispatchers.IO) { db.history().title(url, title, figures.today()) }
}

/** What was opened since [since] (0: ever) is forgotten; with [sitesToo], what sites keep on the phone goes as well. */
fun Browser.forget(since: Long, sitesToo: Boolean) {
    closed.removeAll { it.at >= since }
    write()
    if (since == 0L) pictures.clearIcons()
    if (sitesToo) {
        Privates.clearSites()
        // One web view's cache is every web view's.
        tabs.firstNotNullOfOrNull { it.web }?.clearCache(true)
    }
    scope.launch(Dispatchers.IO) {
        db.history().clearSince(since)
        forgotten(since, sitesToo)
    }
}

// ---- what a site may use ------------------------------------------------------------------------

/** Android's own permissions that [uses] need and the phone hasn't given Dannex yet. */
fun Browser.missing(uses: Set<Use>): List<String> {
    fun given(p: String) = ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED
    return uses.flatMap { use ->
        when (use) {
            // An approximate place is a place: the exact one isn't asked for again.
            Use.LOCATION -> listOf(Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION).let { l -> if (l.any(::given)) emptyList() else l }
            Use.CAMERA -> listOf(Manifest.permission.CAMERA)
            Use.MICROPHONE -> listOf(Manifest.permission.RECORD_AUDIO)
            Use.PROTECTED_VIDEO -> emptyList()
        }
    }.filterNot(::given)
}

/** What the person answered for [u] here (null: asked each time). */
fun SiteEntity.says(u: Use): Boolean? = when (u) {
    Use.LOCATION -> location
    Use.CAMERA -> camera
    Use.MICROPHONE -> microphone
    Use.PROTECTED_VIDEO -> protectedVideo
}

fun SiteEntity.with(u: Use, v: Boolean?): SiteEntity = when (u) {
    Use.LOCATION -> copy(location = v)
    Use.CAMERA -> copy(camera = v)
    Use.MICROPHONE -> copy(microphone = v)
    Use.PROTECTED_VIDEO -> copy(protectedVideo = v)
}

/** [origin] wants [uses] ([by]: its question, which the page may take back): the answer kept for it, else the person is asked. */
internal fun Browser.use(t: Tab, origin: String, uses: Set<Use>, by: Any, answer: (Boolean) -> Unit) {
    val kept = sites.of(origin, t.isPrivate)
    if (uses.any { kept.says(it) == false }) return answer(false)
    if (uses.all { kept.says(it) == true } && missing(uses).isEmpty()) return answer(true)
    ask(
        AskUse(t, origin, uses, by) { yes, remember ->
            if (remember) sites.change(origin, t.isPrivate) { s -> uses.fold(s) { now, u -> now.with(u, yes) } }
            // The page may be gone by now.
            runCatching { answer(yes) }
        },
    )
}

/** The page took its question back. */
internal fun Browser.unasked(by: Any) {
    asks.filter { it is AskUse && it.by === by }.forEach(::dismiss)
}

// ---- links that leave ---------------------------------------------------------------------------

/** A magnet link: Dannex's own torrents, once the person says so. */
internal fun Browser.magnet(t: Tab, link: String) {
    if (link.length > PageFinds.MAX_URL || asks.any { it is AskMagnet && it.link == link }) return
    ask(AskMagnet(t, link, Links.magnetName(link)))
}

/**
 * The link [way] is another app's: asked first, then given to it. No page opens a part of Dannex
 * itself this way, nor an app's inner parts: only what an app offers to browsers.
 */
internal fun Browser.leave(t: Tab, way: Way.OtherApp) {
    if (asks.any { it is AskLeave && it.tab === t }) return
    val intent = runCatching {
        if (way.link.startsWith("intent:", ignoreCase = true)) Intent.parseUri(way.link, Intent.URI_INTENT_SCHEME)
        else Intent(if (way.scheme == "tel") Intent.ACTION_DIAL else Intent.ACTION_VIEW, way.link.toUri())
    }.getOrNull()?.let(::webOnly)
    val page = way.page
    val pm = context.packageManager
    val found = intent?.let { runCatching { pm.resolveActivity(it, PackageManager.MATCH_DEFAULT_ONLY) }.getOrNull() }?.activityInfo

    // A window opened only for that link has nothing to show.
    fun stay() = if (page != null) go(t, page) else if (t.fresh) close(t, quiet = true) else Unit
    fun nobody() {
        if (page == null) say = Browser.Said(Browser.Said.What.NO_APP, way.scheme)
        stay()
    }
    if (intent == null || found?.packageName == context.packageName) return nobody()
    // "android" is the phone's own list of apps to choose from.
    val name = found?.takeIf { it.packageName != "android" }?.let { runCatching { it.applicationInfo.loadLabel(pm).toString() }.getOrNull() }
    ask(
        AskLeave(
            t, Address.host(t.url), name, way.link,
            go = {
                try {
                    context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    if (t.fresh) close(t, quiet = true)
                } catch (_: ActivityNotFoundException) {
                    nobody()
                } catch (_: SecurityException) {
                    nobody()
                }
            },
            stay = ::stay,
        ),
    )
}

/** [i] with only what a link on the web may carry; null when it points where no page may. */
internal fun webOnly(i: Intent): Intent? {
    if (i.data?.scheme?.lowercase() in setOf("file", "content", "javascript", "data")) return null
    i.addCategory(Intent.CATEGORY_BROWSABLE)
    i.component = null
    i.selector = null
    i.clipData = null
    // No rights over files, no other task's window.
    i.flags = 0
    return i
}
