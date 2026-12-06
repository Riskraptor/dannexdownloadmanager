package ke.co.kavangi.dannex.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/**
 * Settings → Privacy and data: the temporary files cleared (never the torrents' working space, an
 * update on its way, or a copy a send still needs), and the report for support with what would
 * say who the person is or what they download taken out.
 */
class DataSettingsTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun file(path: String, bytes: Int): File = File(tmp.root, path).apply {
        parentFile!!.mkdirs()
        writeBytes(ByteArray(bytes))
    }

    @Test
    fun clearing_the_cache_keeps_what_is_still_needed() {
        file("torrents/session.dat", 100)
        file("update/dannex.apk", 400)
        file("reports/dannex-report.txt", 30)
        file("leftover.tmp", 20)
        val waiting = file("uploads/waiting.bin", 50)
        file("uploads/sent-long-ago.bin", 70)
        val cache = tmp.root
        val clearable = Caches.clearable(cache, inUse = setOf(waiting.absolutePath), keep = Caches.KEEP + "update")
        assertEquals(setOf("reports", "leftover.tmp", "sent-long-ago.bin"), clearable.map { it.name }.toSet())
        assertEquals(120L, Caches.size(clearable))
        assertEquals(120L, Caches.clear(clearable))
        assertTrue(File(cache, "torrents/session.dat").exists())
        assertTrue(File(cache, "update/dannex.apk").exists())
        assertTrue(waiting.exists())
        assertFalse(File(cache, "reports").exists())
        assertEquals(0L, Caches.size(Caches.clearable(cache, setOf(waiting.absolutePath), Caches.KEEP + "update")))
        // No update on its way: its leftovers go too.
        assertEquals(listOf("update"), Caches.clearable(cache, setOf(waiting.absolutePath)).map { it.name })
    }

    @Test
    fun the_report_keeps_sites_but_not_addresses_files_or_keys() {
        val s = SupportReport::strip
        assertEquals("GET https://cdn.example.org/… failed", s("GET https://cdn.example.org/videos/secret-name.mp4?token=abc failed"))
        assertEquals("from http://[address]/…", s("from http://192.168.1.20:7654/api/list"))
        assertEquals("magnet:[hidden]", s("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Film"))
        assertEquals("open content://com.android.externalstorage.documents/[hidden]", s("open content://com.android.externalstorage.documents/tree/primary%3AMovies"))
        assertEquals("Authorization: Bearer [hidden]", s("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.e30.abc"))
        assertEquals("token=[hidden] key: [hidden]", s("token=s3cr3t key: hunter2"))
        assertEquals("mail [e-mail]", s("mail someone@example.com"))
        assertEquals("peer [address] and [address]", s("peer 10.0.0.7 and fe80:0000:0000:0000:0202:b3ff:fe1e:8329"))
        assertEquals("loopback 127.0.0.1", s("loopback 127.0.0.1"))
        assertEquals("saved /storage/emulated/0/Download/Dannex/[file]", s("saved /storage/emulated/0/Download/Dannex/My Holiday 2026.mp4"))
        assertEquals("in /storage/emulated/0/Movies/Our Trip/[file] now", s("in /storage/emulated/0/Movies/Our Trip/day one.mkv now"))
        assertEquals("id [id]", s("id 0123456789abcdef0123456789abcdef"))
        // DDM's own words stay as they are.
        assertEquals("Downloads: running 2, paused 1", s("Downloads: running 2, paused 1"))
    }
}
