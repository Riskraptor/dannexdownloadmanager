package com.example

import com.example.downloads.DownloadPlanner
import com.example.naming.FileTypes
import com.example.naming.TitleFormatter
import com.example.player.SidecarSubtitleFinder
import com.example.remote.PairingLink
import com.example.torrent.TorrentFileItem
import com.example.torrent.TorrentStreamPlanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NamingAndPlannerTest {

    @Test
    fun `extOfType strips charset and maps common types`() {
        assertEquals("mp4", FileTypes.extOfType("video/mp4"))
        assertEquals("mkv", FileTypes.extOfType("video/x-matroska; codecs=avc1"))
        assertEquals("mp3", FileTypes.extOfType("audio/mpeg"))
        assertEquals("apk", FileTypes.extOfType("application/vnd.android.package-archive"))
        assertEquals("torrent", FileTypes.extOfType("application/x-bittorrent"))
        assertNull(FileTypes.extOfType("application/octet-stream"))
        assertNull(FileTypes.extOfType(null))
    }

    @Test
    fun `typed appends missing extension and replaces script extensions`() {
        assertEquals("episode_01.mp4", FileTypes.typed("episode_01", "video/mp4"))
        assertEquals("download.apk", FileTypes.typed("download.php", "application/vnd.android.package-archive"))
        assertEquals("export.pdf", FileTypes.typed("export.aspx", "application/pdf"))
        assertEquals("archive.tar.gz", FileTypes.typed("archive.tar.gz", "application/gzip"))
    }

    @Test
    fun `parseContentDispositionFilename handles rfc5987 and quoted names`() {
        assertEquals(
            "Ubuntu 24.04.iso",
            FileTypes.parseContentDispositionFilename("attachment; filename=\"Ubuntu 24.04.iso\"")
        )
        assertEquals(
            "my video file.mp4",
            FileTypes.parseContentDispositionFilename("attachment; filename*=UTF-8''my%20video%20file.mp4")
        )
    }

    @Test
    fun `niceTitle cleans scene tags underscores and site prefixes`() {
        assertEquals(
            "Big Buck Bunny 2008",
            TitleFormatter.niceTitle(null, "Big.Buck.Bunny.2008.1080p.WEB-DL.x264.mkv")
        )
        assertEquals(
            "Nature Documentary",
            TitleFormatter.niceTitle("www.example.com - Nature_Documentary [ABCD1234] 720p", "doc.mp4")
        )
    }

    @Test
    fun `pairingLink parses modern QR link with ca and legacy link without ca`() {
        val sha = "a".repeat(64)
        val modern = PairingLink.parse("https://192.168.1.50:8463/#pair=12345678&ca=$sha")
        assertNotNull(modern)
        assertEquals("192.168.1.50", modern!!.host)
        assertEquals(8463, modern.port)
        assertEquals("12345678", modern.code)
        assertEquals(sha, modern.caSha256)

        val legacy = PairingLink.parse("https://192.168.1.50:8463/#pair=87654321")
        assertNotNull(legacy)
        assertNull(legacy!!.caSha256)

        assertNull(PairingLink.parse("http://192.168.1.50:8463/#pair=12345678"))
        assertNull(PairingLink.parse("https://192.168.1.50:8463/#pair=1234"))
    }

    @Test
    fun `pairingLink manual input parses IPv4 IPv6 and default port`() {
        val v4 = PairingLink.fromManualInput("192.168.1.10:9000", "1122-3344")
        assertNotNull(v4)
        assertEquals("192.168.1.10", v4!!.host)
        assertEquals(9000, v4.port)
        assertEquals("11223344", v4.code)

        val v6 = PairingLink.fromManualInput("[fe80::1]:8463", "11223344")
        assertNotNull(v6)
        assertEquals("fe80::1", v6!!.host)
        assertEquals(8463, v6.port)
    }

    @Test
    fun `downloadPlanner splits ranges cleanly and respects minimum chunk size`() {
        val segments = DownloadPlanner.planSegments(totalBytes = 10_000_000L, requestedConnections = 4, acceptsRanges = true)
        assertEquals(4, segments.size)
        assertEquals(0L, segments.first().startByte)
        assertEquals(9_999_999L, segments.last().endByte)
        for (i in 0 until segments.lastIndex) {
            assertEquals(segments[i].endByte + 1, segments[i + 1].startByte)
        }

        val noRange = DownloadPlanner.planSegments(totalBytes = 10_000_000L, requestedConnections = 4, acceptsRanges = false)
        assertEquals(1, noRange.size)

        val tiny = DownloadPlanner.planSegments(totalBytes = 100_000L, requestedConnections = 4, acceptsRanges = true)
        assertEquals(1, tiny.size)
    }

    @Test
    fun `downloadPlanner retry and unreachable backoff cap at 60s`() {
        assertEquals(2_000L, DownloadPlanner.retryDelayMillis(1))
        assertEquals(4_000L, DownloadPlanner.retryDelayMillis(2))
        assertEquals(8_000L, DownloadPlanner.retryDelayMillis(3))
        assertEquals(16_000L, DownloadPlanner.retryDelayMillis(4))
        assertEquals(60_000L, DownloadPlanner.retryDelayMillis(5))

        assertEquals(2_000L, DownloadPlanner.unreachableBackoffMillis(1))
        assertEquals(4_000L, DownloadPlanner.unreachableBackoffMillis(2))
        assertEquals(60_000L, DownloadPlanner.unreachableBackoffMillis(8))
    }

    @Test
    fun `torrentStreamPlanner prioritizes header footer and lookahead`() {
        val window = TorrentStreamPlanner.planStreamingPieces(
            fileFirstPiece = 10,
            fileLastPiece = 509,
            currentPiece = 50,
            lookaheadCount = 12
        )
        assertTrue(10 in window.headerPieces)
        assertTrue(509 in window.footerPieces)
        assertEquals(50..61, window.lookaheadPieces)
    }

    @Test
    fun `sidecarSubtitleFinder puts preferred language first`() {
        val video = TorrentFileItem(0, "Show/Episode01.mkv", "Episode01.mkv", 1_000_000L)
        val subDe = TorrentFileItem(1, "Show/Episode01.de.srt", "Episode01.de.srt", 10_000L)
        val subEn = TorrentFileItem(2, "Show/Episode01.en.vtt", "Episode01.en.vtt", 10_000L)
        val other = TorrentFileItem(3, "Show/Other.en.srt", "Other.en.srt", 10_000L)

        val found = SidecarSubtitleFinder.findInTorrentFiles(
            infoHash = "0123456789abcdef0123456789abcdef01234567",
            videoFile = video,
            allFiles = listOf(video, subDe, subEn, other),
            preferredLanguage = "en"
        )
        assertEquals(2, found.size)
        assertEquals("en", found.first().language)
        assertFalse(found.any { it.label == "Other.en.srt" })
    }
}
