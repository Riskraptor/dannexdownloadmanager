package ke.co.kavangi.dannex.torrent

import ke.co.kavangi.dannex.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Settings → Torrents' sharing rules and port, decided apart from libtorrent. */
class TorrentRulesTest {
    private val gb = 1024L * 1024 * 1024

    @Test
    fun a_complete_torrent_shares_only_when_asked() {
        assertFalse(TorrentRules.seeds(Settings(torrentSeed = false), onMobile = false, uploaded = 0, size = gb, seedingSeconds = 0))
        assertTrue(TorrentRules.seeds(Settings(torrentSeed = true), onMobile = false, uploaded = 0, size = gb, seedingSeconds = 0))
    }

    @Test
    fun on_mobile_data_it_shares_only_when_allowed() {
        val s = Settings(torrentSeed = true, seedOnMobile = false)
        assertFalse(TorrentRules.seeds(s, onMobile = true, uploaded = 0, size = gb, seedingSeconds = 0))
        assertTrue(TorrentRules.seeds(s.copy(seedOnMobile = true), onMobile = true, uploaded = 0, size = gb, seedingSeconds = 0))
    }

    @Test
    fun it_stops_at_the_ratio_or_the_time() {
        val s = Settings(torrentSeed = true, seedRatio = 150, seedMinutes = 60)
        assertTrue(TorrentRules.seeds(s, false, uploaded = gb, size = gb, seedingSeconds = 59 * 60))
        assertFalse(TorrentRules.seeds(s, false, uploaded = gb * 3 / 2, size = gb, seedingSeconds = 0))
        assertFalse(TorrentRules.seeds(s, false, uploaded = 0, size = gb, seedingSeconds = 60 * 60))
        // No limits: forever.
        assertTrue(TorrentRules.seeds(Settings(torrentSeed = true), false, uploaded = gb * 50, size = gb, seedingSeconds = 1_000_000))
    }

    @Test
    fun it_listens_on_the_port_chosen_or_one_of_its_own() {
        assertEquals("0.0.0.0:51413,[::]:51413", TorrentRules.listen(51413))
        assertEquals("0.0.0.0:0,[::]:0", TorrentRules.listen(0))
        assertEquals("0.0.0.0:0,[::]:0", TorrentRules.listen(80))
        assertEquals("0.0.0.0:0,[::]:0", TorrentRules.listen(70000))
    }
}
