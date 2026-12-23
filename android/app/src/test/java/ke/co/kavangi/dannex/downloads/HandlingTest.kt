package ke.co.kavangi.dannex.downloads

import ke.co.kavangi.dannex.core.Checksums
import ke.co.kavangi.dannex.data.DownloadEntity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is done to a download by hand, as far as it needs no phone: its new name, its checksum, its speed's line. */
class HandlingTest {
    @Test
    fun a_new_name_keeps_the_files_type() {
        assertEquals("Holiday.mp4", renamed("VID_0012.mp4", "Holiday"))
        assertEquals("Holiday.mp4", renamed("VID_0012.mp4", " Holiday.mp4 "))
        assertEquals("another type, meant", "Holiday.mkv", renamed("VID_0012.mp4", "Holiday.mkv"))
        assertEquals("a number isn't a type", "Report 2.0.pdf", renamed("report.pdf", "Report 2.0"))
        assertEquals("no type before, none after", "notes", renamed("readme", "notes"))
        assertFalse(renamed("a.mp4", "one/two").contains('/'))
    }

    @Test
    fun checksums_are_those_everyone_computes() {
        val c = Checksums.of("abc".byteInputStream())
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", c.sha256)
        assertEquals("a9993e364706816aba3e25717850c26c9cd0d89d", c.sha1)
        assertEquals("900150983cd24fb0d6963f7d28e17f72", c.md5)
        var read = 0L
        Checksums.of(ByteArray(300_000).inputStream()) { read = it }
        assertEquals(300_000, read)
    }

    @Test
    fun a_checksum_is_known_however_a_site_writes_it() {
        val c = Checksums.of("abc".byteInputStream())
        assertEquals("SHA-256", c.matches("SHA256: BA7816BF 8F01CFEA 414140DE 5DAE2223 B00361A3 96177A9C B410FF61 F20015AD"))
        assertEquals("MD5", c.matches("900150983cd24fb0d6963f7d28e17f72\n"))
        assertNull(c.matches("900150983cd24fb0d6963f7d28e17f73"))
        assertTrue(Checksums.looksRight("md5:900150983cd24fb0d6963f7d28e17f72"))
        assertFalse(Checksums.looksRight("900150983cd24f"))
        assertFalse(Checksums.looksRight("z".repeat(32)))
    }

    @Test
    fun a_speed_line_holds_the_last_minute() {
        val line = SpeedLine(size = 4)
        assertEquals(emptyList<Long>(), line.values())
        (1L..3L).forEach(line::add)
        assertEquals(listOf(1L, 2L, 3L), line.values())
        line.add(-5)
        line.add(9)
        assertEquals("the oldest gone, never under nothing", listOf(2L, 3L, 0L, 9L), line.values())
    }

    @Test
    fun whether_it_can_go_on_is_known_once_the_server_answered() {
        val d = DownloadEntity(url = "https://example.org/a", fileName = "a", dir = "/")
        assertNull(resumes(d))
        assertEquals(true, resumes(d.copy(resumable = true)))
        assertEquals(false, resumes(d.copy(finalUrl = "https://example.org/a")))
    }
}
