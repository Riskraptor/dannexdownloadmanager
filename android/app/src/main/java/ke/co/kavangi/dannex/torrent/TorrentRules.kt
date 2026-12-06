package ke.co.kavangi.dannex.torrent

import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.data.TorrentEncryption
import org.libtorrent4j.SettingsPack
import org.libtorrent4j.swig.settings_pack

/** What Settings → Torrents asks of libtorrent, decided apart from it (tested on its own). */
object TorrentRules {
    /**
     * Whether a complete torrent keeps sharing under [s]: seeding on, allowed on mobile data
     * when [onMobile], below the ratio ([uploaded] of [size]) and the time ([seedingSeconds]).
     */
    fun seeds(s: Settings, onMobile: Boolean, uploaded: Long, size: Long, seedingSeconds: Long): Boolean {
        if (!s.torrentSeed) return false
        if (onMobile && !s.seedOnMobile) return false
        if (s.seedRatio > 0 && size > 0 && uploaded * 100 >= size * s.seedRatio) return false
        if (s.seedMinutes > 0 && seedingSeconds >= s.seedMinutes * 60L) return false
        return true
    }

    /** The addresses libtorrent listens on: [port] on every interface, or one it picks (0). */
    fun listen(port: Int): String {
        val p = if (port in PORTS) port else 0
        return "0.0.0.0:$p,[::]:$p"
    }

    /** libtorrent's encryption policy and level for [e]. */
    fun encryption(e: TorrentEncryption): Pair<Int, Int> = when (e) {
        TorrentEncryption.REQUIRE -> settings_pack.enc_policy.pe_forced.swigValue() to settings_pack.enc_level.pe_rc4.swigValue()
        TorrentEncryption.PREFER -> settings_pack.enc_policy.pe_enabled.swigValue() to settings_pack.enc_level.pe_both.swigValue()
        TorrentEncryption.OFF -> settings_pack.enc_policy.pe_disabled.swigValue() to settings_pack.enc_level.pe_both.swigValue()
    }

    /** The session-wide part of [s]: port, rate limits, encryption and DHT. */
    fun pack(s: Settings, sp: SettingsPack = SettingsPack()): SettingsPack {
        sp.listenInterfaces(listen(s.torrentPort))
        sp.downloadRateLimit(s.torrentDownloadLimit.coerceAtLeast(0) * 1024)
        sp.uploadRateLimit(s.torrentUploadLimit.coerceAtLeast(0) * 1024)
        val (policy, level) = encryption(s.torrentEncryption)
        sp.setInteger(settings_pack.int_types.out_enc_policy.swigValue(), policy)
        sp.setInteger(settings_pack.int_types.in_enc_policy.swigValue(), policy)
        sp.setInteger(settings_pack.int_types.allowed_enc_level.swigValue(), level)
        sp.setBoolean(settings_pack.bool_types.prefer_rc4.swigValue(), s.torrentEncryption == TorrentEncryption.REQUIRE)
        sp.setBoolean(settings_pack.bool_types.enable_dht.swigValue(), s.torrentDht)
        return sp
    }

    /** Ports a person may pick (below 1024 need rights an app hasn't). */
    val PORTS = 1024..65535
}
