package ke.co.kavangi.dannex.naming

import java.net.URI

/**
 * Whether an address is a video's (or a song's) page rather than a file: what DDM looks for the
 * video in, on the phone ([ke.co.kavangi.dannex.video.VideoDesk]) or on a paired computer, as
 * `crates/tools/src/pages.rs` `is_video_page` decides, plus the share links apps hand out for
 * them (TikTok's `vm.tiktok.com/…`), which [isShortLink] says to follow first.
 */
object VideoPages {

    fun isVideoPage(url: String): Boolean {
        val u = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        if (u.scheme?.lowercase() !in setOf("http", "https")) return false
        val h = (u.host ?: return false).lowercase().removePrefix("www.").let { if (it.startsWith("m.")) it.removePrefix("m.") else it }
        val path = u.rawPath ?: ""
        val segs = path.split('/').filter { it.isNotEmpty() }
        val query = (u.rawQuery ?: "").split('&').mapNotNull { p -> p.split('=', limit = 2).takeIf { it.size == 2 && it[1].isNotEmpty() }?.get(0) }
        fun q(k: String) = k in query
        if (isShortLink(url)) return true
        return when (h) {
            "youtube.com", "music.youtube.com", "youtube-nocookie.com" ->
                (path == "/watch" && q("v")) || (path == "/playlist" && q("list")) ||
                    (segs.size >= 2 && segs[0] in setOf("shorts", "live", "embed", "v"))
            "youtu.be", "dai.ly", "fb.watch", "v.redd.it", "clips.twitch.tv" -> segs.size == 1
            "vimeo.com" -> segs.any { s -> s.isNotEmpty() && s.all { it.isDigit() } }
            "player.vimeo.com" -> segs.size >= 2 && segs[0] == "video"
            "dailymotion.com" -> segs.size >= 2 && segs[0] == "video"
            "geo.dailymotion.com" -> segs.firstOrNull() == "player" && q("video")
            "twitch.tv" -> (segs.size == 2 && segs[0] == "videos") || (segs.size == 3 && segs[1] == "clip")
            "tiktok.com" -> segs.size == 3 && segs[1] == "video"
            "x.com", "twitter.com" -> segs.size >= 3 && segs[1] == "status"
            "instagram.com" -> segs.size >= 2 && segs[0] in setOf("reel", "reels", "p", "tv")
            "facebook.com" -> ((path == "/watch" || path == "/watch/") && q("v")) ||
                (segs.size >= 2 && segs[1] == "videos") || (segs.size >= 2 && segs[0] == "reel")
            "reddit.com", "old.reddit.com" -> segs.size >= 4 && segs[0] == "r" && segs[2] == "comments"
            "soundcloud.com" -> (segs.size == 2 && segs[0] !in setOf("discover", "search", "you", "stream")) ||
                (segs.size == 3 && segs[1] == "sets")
            "mixcloud.com" -> segs.size == 2 && segs[0] !in setOf("discover", "search")
            "audiomack.com" -> segs.size == 3 && segs[1] in setOf("song", "album", "playlist")
            "boomplay.com" -> segs.size >= 2 && segs[0] in setOf("songs", "albums", "playlists", "episode", "podcasts", "video")
            "bilibili.com" -> segs.size >= 2 && segs[0] == "video"
            "rumble.com" -> segs.firstOrNull()?.let { it.startsWith('v') && it.contains('-') } == true
            else -> h.endsWith(".bandcamp.com") && segs.size == 2 && segs[0] in setOf("track", "album")
        }
    }

    /** Whether an address is a channel's or an album's own page: many videos to choose from. */
    fun isListPage(url: String): Boolean {
        val u = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        if (u.scheme?.lowercase() !in setOf("http", "https")) return false
        val h = (u.host ?: return false).lowercase().removePrefix("www.").removePrefix("m.")
        val segs = (u.rawPath ?: "").split('/').filter { it.isNotEmpty() }
        return when (h) {
            "youtube.com", "music.youtube.com" -> segs.isNotEmpty() && (segs[0].startsWith('@') || (segs.size >= 2 && segs[0] in setOf("channel", "c", "user")))
            "vimeo.com" -> segs.size >= 2 && segs[0] in setOf("channels", "showcase", "album")
            "dailymotion.com" -> segs.size >= 2 && segs[0] == "playlist"
            else -> false
        }
    }

    /**
     * Whether an address is a social site's post, which may hold several photos and videos at
     * once (a Facebook post or album and the `facebook.com/share/…` links its app hands out, an
     * Instagram carousel, a post on X, a TikTok photo slideshow, a Reddit gallery, a Pinterest
     * pin, a Threads, Tumblr or Bluesky post, a YouTube community post), as
     * `crates/tools/src/pages.rs` `is_post_page` decides: a computer's DDM finds every photo and
     * video in it; the phone finds its videos.
     */
    fun isPostPage(url: String): Boolean {
        val u = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        if (u.scheme?.lowercase() !in setOf("http", "https")) return false
        var h = (u.host ?: return false).lowercase()
        for (p in listOf("www.", "m.", "mobile.", "web.", "mbasic.", "old.", "new.")) {
            if (h.startsWith(p)) {
                h = h.removePrefix(p)
                break
            }
        }
        val path = u.rawPath ?: ""
        val segs = path.split('/').filter { it.isNotEmpty() }
        val query = (u.rawQuery ?: "").split('&').mapNotNull { p -> p.split('=', limit = 2).takeIf { it.size == 2 && it[1].isNotEmpty() }?.get(0) }
        fun q(k: String) = k in query
        fun numeric(s: String) = s.isNotEmpty() && s.all { it.isDigit() }
        return when {
            h == "facebook.com" ->
                (segs.size >= 2 && segs[0] == "share") ||
                    (segs.size >= 3 && segs[1] in setOf("posts", "videos", "photos")) ||
                    (segs.size >= 2 && segs[0] in setOf("reel", "videos")) ||
                    (segs.size >= 4 && segs[0] == "groups" && segs[2] in setOf("posts", "permalink")) ||
                    (segs.size >= 2 && segs[0] == "media" && segs[1] == "set") ||
                    ((path == "/watch" || path == "/watch/") && q("v")) ||
                    (segs.size == 1 && segs[0] in setOf("photo", "photo.php") && (q("fbid") || q("set"))) ||
                    (segs.size == 1 && segs[0] in setOf("permalink.php", "story.php") && q("story_fbid"))
            h == "fb.watch" || h == "vm.tiktok.com" || h == "vt.tiktok.com" || h == "redd.it" || h == "pin.it" -> segs.size == 1
            h == "instagram.com" ->
                (segs.size >= 2 && segs[0] in setOf("p", "reel", "reels", "tv")) ||
                    (segs.size >= 3 && segs[1] in setOf("p", "reel"))
            h == "x.com" || h == "twitter.com" -> segs.size >= 3 && segs[1] == "status" && numeric(segs[2])
            h == "tiktok.com" -> segs.size == 3 && segs[1] in setOf("video", "photo")
            h == "reddit.com" ->
                (segs.size >= 4 && segs[0] in setOf("r", "user", "u") && segs[2] == "comments") ||
                    (segs.size == 4 && segs[0] == "r" && segs[2] == "s") ||
                    (segs.size >= 2 && segs[0] in setOf("gallery", "comments"))
            h == "pinterest.com" || h.startsWith("pinterest.") || h.endsWith(".pinterest.com") ->
                segs.size >= 2 && segs[0] == "pin"
            h == "threads.net" || h == "threads.com" -> segs.size >= 3 && segs[0].startsWith('@') && segs[1] == "post"
            h == "tumblr.com" -> segs.size >= 2 && numeric(segs[1])
            h.endsWith(".tumblr.com") -> segs.size >= 2 && segs[0] == "post"
            h == "bsky.app" -> segs.size == 4 && segs[0] == "profile" && segs[2] == "post"
            h == "youtube.com" -> segs.size == 2 && segs[0] == "post"
            else -> false
        }
    }

    /**
     * An app's short share link for a video (TikTok's `vm.tiktok.com/ZM…/`, X's `t.co/…`): it
     * leads to the video's page, which is what a computer's DDM must be given.
     */
    fun isShortLink(url: String): Boolean {
        val u = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        val h = u.host?.lowercase() ?: return false
        val segs = (u.rawPath ?: "").split('/').filter { it.isNotEmpty() }
        return when (h) {
            "vm.tiktok.com", "vt.tiktok.com" -> segs.size == 1
            "tiktok.com", "www.tiktok.com", "m.tiktok.com" -> segs.size == 2 && segs[0] == "t"
            "t.co", "on.soundcloud.com", "pin.it" -> segs.size == 1
            else -> false
        }
    }
}
