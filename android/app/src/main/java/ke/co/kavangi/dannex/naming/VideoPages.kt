package ke.co.kavangi.dannex.naming

import java.net.URI

/**
 * Whether an address is a video's (or a song's) page rather than a file: what only a computer's
 * DDM can save (it finds the video in the page), as `crates/tools/src/pages.rs` `is_video_page`
 * decides, plus the share links apps hand out for them (TikTok's `vm.tiktok.com/…`), which
 * [isShortLink] says to follow first.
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
