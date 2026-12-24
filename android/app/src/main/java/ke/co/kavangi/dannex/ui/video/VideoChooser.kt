package ke.co.kavangi.dannex.ui.video

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.video.Address
import ke.co.kavangi.dannex.video.Asks
import ke.co.kavangi.dannex.video.Choice
import ke.co.kavangi.dannex.video.LastChoice
import ke.co.kavangi.dannex.video.ListEntry
import ke.co.kavangi.dannex.video.Looked
import ke.co.kavangi.dannex.video.Offer
import ke.co.kavangi.dannex.video.PageList
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageRef
import ke.co.kavangi.dannex.video.PageVideo
import ke.co.kavangi.dannex.video.Planner
import ke.co.kavangi.dannex.video.Tools
import ke.co.kavangi.dannex.video.VideoDesk
import ke.co.kavangi.dannex.video.Wanted
import ke.co.kavangi.dannex.video.Why
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** What the video sheet shows. */
sealed interface Show {
    data object Looking : Show

    /** This phone can't read pages itself. */
    data class Unable(val able: Tools.Able) : Show

    data class One(val pick: Pick) : Show
    data class Post(val title: String, val site: String, val picks: List<Pick>) : Show
    data class Many(val pick: ListPick) : Show
    data class Failed(val why: Why, val words: String? = null) : Show

    /** A file of that name is in the folder already: both, the new one, or none. */
    data class Taken(val name: String, val folder: String) : Show

    /** [count] added; [there] were among the downloads already. */
    data class Saved(val count: Int, val there: Int) : Show
}

/** One video's choices as the person makes them. */
class Pick(val video: PageVideo, offer: Offer, choice: Choice?, subtitles: List<String>, private val again: (String?) -> Offer) {
    var offer by mutableStateOf(offer)
        private set
    var choice by mutableStateOf(choice)
    var language by mutableStateOf<String?>(null)
        private set
    var subtitles by mutableStateOf(subtitles)
    var from by mutableStateOf(0L)
        private set
    var to by mutableStateOf(0L)
        private set
    var ticked by mutableStateOf(true)

    /** Its length in ms; 0: not told (a live broadcast). */
    val length: Long = (video.seconds * 1000).toLong()
    val part: Boolean get() = from > 0 || to > 0

    /** The sound in another language: the rows anew, the same quality ticked. */
    fun speak(code: String) {
        language = code
        offer = again(code)
        choice = offer.videos.firstOrNull { it.key == choice?.key } ?: offer.sounds.firstOrNull { it.key == choice?.key } ?: offer.at(choice?.lines ?: 0) ?: offer.sounds.firstOrNull()
    }

    fun subtitle(key: String, on: Boolean) {
        subtitles = if (on) subtitles + key else subtitles - key
    }

    /** Only from [a] to [b] (ms), put in order and inside the video; the whole of it is no part. */
    fun part(a: Long, b: Long) {
        val end = if (length > 0) length else Long.MAX_VALUE
        val x = a.coerceIn(0, end)
        val y = if (b <= 0) end else b.coerceIn(0, end)
        val lo = minOf(x, y)
        val hi = maxOf(x, y)
        from = if (hi - lo < SHORTEST) 0 else lo
        to = if (hi - lo < SHORTEST || hi >= end) 0 else hi
    }

    /** About how large what is chosen will be; 0: not known. */
    val size: Long get() = choice?.let { if (part) Planner.partOf(it.size, video.seconds, from, to) else it.size } ?: 0

    fun wanted(signedIn: Boolean): Wanted? = choice?.let { Planner.wanted(video, it, subtitles, language, from, to, Wanted(signedIn = signedIn)) }

    private companion object {
        /** No part shorter than a second. */
        const val SHORTEST = 1_000L
    }
}

/** A playlist's or a channel's choices. */
class ListPick(val list: PageList, more: Boolean, quality: LastChoice, entries: List<ListEntry> = list.entries) {
    var entries by mutableStateOf(entries)
        internal set
    var more by mutableStateOf(more)
        internal set
    var loading by mutableStateOf(false)
        internal set

    /** By address: what is ticked. */
    var ticked by mutableStateOf(emptySet<String>())
    var query by mutableStateOf("")
    var quality by mutableStateOf(quality)
    var numbered by mutableStateOf(false)

    /** Addresses ([Address.key]) that are among the phone's downloads. */
    var there by mutableStateOf(emptySet<String>())
        internal set

    val shown: List<ListEntry> get() = query.trim().let { q -> if (q.isEmpty()) entries else entries.filter { it.title.contains(q, true) } }
    val chosen: List<ListEntry> get() = entries.filter { it.url in ticked }

    /** Lists inside this one (a channel's Videos, Shorts, Live): opened, not ticked. */
    val lists: Boolean get() = entries.isNotEmpty() && entries.all { it.list }

    fun has(e: ListEntry) = Address.key(e.url) in there
    fun can(e: ListEntry) = !e.unavailable && !e.list

    fun tick(e: ListEntry) {
        if (can(e)) ticked = if (e.url in ticked) ticked - e.url else ticked + e.url
    }

    /** Every one shown ticked (but what is there already), or, when they all are, none of them. */
    fun tickAll() {
        val all = shown.filter { can(it) && !has(it) }.ifEmpty { shown.filter { can(it) } }.map { it.url }
        ticked = if (ticked.containsAll(all)) ticked - all.toSet() else ticked + all
    }

    val allTicked: Boolean get() = shown.any { can(it) } && shown.filter { can(it) && !has(it) }.ifEmpty { shown.filter { can(it) } }.all { it.url in ticked }
}

/**
 * The video sheet's doings, apart from how it is drawn: the page is looked at, what it offers is
 * chosen from, the chosen is saved.
 */
class VideoChooser(
    private val desk: VideoDesk,
    /** The sheet's own: closing it ends a look. */
    private val scope: CoroutineScope,
    /** The app's: what was chosen is added though the sheet closes. */
    private val keep: CoroutineScope,
    start: PageRef,
    private val media: PageMedia? = null,
    private val folderUri: String? = null,
    /** The pages among the phone's downloads. */
    private val there: suspend () -> List<String> = { emptyList() },
    /** The queue what is saved waits in; null: Settings' choice. */
    queue: Long? = null,
) {
    var page by mutableStateOf(start)
        private set

    /** The queue what is saved waits in, as the person chose it here; null: Settings' choice. */
    var queue by mutableStateOf(queue)
    var show by mutableStateOf<Show>(Show.Looking)
        private set

    /** The person said their sign-in for this site may go with the look-up. */
    var signedIn by mutableStateOf(false)
        private set
    var saving by mutableStateOf(false)
        private set

    private class Step(val page: PageRef, val show: Show)

    /** Where Back goes: the list a video was opened from, the channel a list was. */
    private var back by mutableStateOf(emptyList<Step>())
    val canGoBack: Boolean get() = back.isNotEmpty()

    private var look: Job? = null
    private var refused: Pair<Show, (Duplicates) -> Unit>? = null

    /** The site's name for the person: `youtube.com`. */
    val site: String get() = Address.host(page.url)?.removePrefix("www.")?.removePrefix("m.") ?: page.url

    /** The browser has cookies for this site that weren't used: the person may say to. */
    val canSignIn: Boolean get() = !signedIn && media == null && !page.cookies.isNullOrBlank()

    /** The playlist this video was opened in, when its address says so. */
    val around: String? get() = Address.listOf(page.url)?.takeIf { l -> back.none { it.page.url == l } }

    private fun asked() = if (signedIn || media != null) page else page.copy(cookies = null)

    fun start() {
        look?.cancel()
        if (media == null && !desk.canLook(page.url) && desk.able != Tools.Able.YES) {
            show = Show.Unable(desk.able)
            return
        }
        show = Show.Looking
        look = scope.launch { show = shown(desk.look(asked(), media)) }
    }

    /** Again, with the person's sign-in for the site. */
    fun withSignIn() {
        signedIn = true
        start()
    }

    private suspend fun shown(a: Looked): Show = when (a) {
        is Looked.Video -> Show.One(pick(a))
        is Looked.Post -> if (a.videos.size == 1) Show.One(pick(a.videos[0])) else Show.Post(a.title, a.site, a.videos.map { pick(it) })
        is Looked.Many -> Show.Many(ListPick(a.list, a.more, desk.usualFor(a.list.site)).also { it.there = there().mapTo(HashSet()) { p -> Address.key(p) } })
        is Looked.Failed -> Show.Failed(a.why, a.words)
    }

    private fun pick(v: Looked.Video) = Pick(v.video, v.offer, desk.usual(v.video, v.offer), desk.usualSubtitles(v.video, v.offer)) { code -> desk.offer(v.video, code) }

    /** A list inside a channel, the playlist around a video, or one entry on its own. */
    fun open(url: String, title: String? = null) {
        back = back + Step(page, show)
        page = page.copy(url = url, title = title, referer = page.url)
        start()
    }

    /** Back to where this was opened from. */
    fun goBack() {
        val last = back.lastOrNull() ?: return
        look?.cancel()
        back = back.dropLast(1)
        page = last.page
        show = last.show
        // A look that was cut short begins again.
        if (last.show == Show.Looking) start()
    }

    /** The next entries of the list; [whole]: to its end, all ticked. */
    fun more(l: ListPick, whole: Boolean = false) {
        if (l.loading || !l.more) return
        l.loading = true
        scope.launch {
            try {
                do {
                    val a = desk.look(asked(), null, l.entries.size + 1)
                    if (a !is Looked.Many) {
                        // The list ends here, or the site had enough: what came stays.
                        l.more = a is Looked.Failed && a.why.passing
                        break
                    }
                    val known = l.entries.mapTo(HashSet()) { it.url }
                    val new = a.list.entries.filter { known.add(it.url) }
                    l.entries = l.entries + new
                    l.more = a.more && new.isNotEmpty()
                    if (whole) l.ticked = l.ticked + l.entries.filter { l.can(it) && !l.has(it) }.map { it.url }
                } while (whole && l.more && l.entries.size < Asks.MAX_ENTRIES)
            } finally {
                l.loading = false
            }
        }
    }

    fun save(p: Pick, duplicates: Duplicates? = null) {
        val c = p.choice ?: return
        val w = p.wanted(signedIn) ?: return
        run(again = { d -> save(p, d) }) { listOf(desk.save(page, p.video, c, w, folderUri, queue, duplicates = duplicates)) }
    }

    fun save(picks: List<Pick>) = run {
        picks.mapNotNull { p ->
            val c = p.choice ?: return@mapNotNull null
            desk.save(page, p.video, c, p.wanted(signedIn) ?: return@mapNotNull null, folderUri, queue, duplicates = Duplicates.RENAME)
        }
    }

    fun save(l: ListPick) {
        val from = asked()
        desk.remember(l.list.site, l.quality, privately = page.privately)
        run { l.chosen.map { e -> desk.save(from, e, l.quality, if (l.numbered) e.index else 0, folderUri, queue) } }
    }

    private fun run(again: ((Duplicates) -> Unit)? = null, block: suspend () -> List<Added>) {
        if (saving) return
        saving = true
        val before = show
        keep.launch {
            try {
                val all = block()
                val taken = all.singleOrNull() as? Added.NameTaken
                show = if (taken != null && again != null) {
                    refused = before to again
                    Show.Taken(taken.name, taken.folder)
                } else {
                    Show.Saved(all.count { it is Added.New }, all.count { it !is Added.New })
                }
            } finally {
                saving = false
            }
        }
    }

    /** What to do with a name that is taken. */
    fun answer(d: Duplicates) {
        val (before, again) = refused ?: return
        refused = null
        show = before
        if (d != Duplicates.SKIP) again(d)
    }
}
