package ke.co.kavangi.dannex.naming

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The desktop's naming tests (crates/engine/src/naming*.rs), ported: the phone names files the same way. */
class NamingTest {

    @Test
    fun a_name_without_an_extension_takes_its_types() {
        val apk = "application/vnd.android.package-archive"
        assertEquals("abc123.apk", Types.typed("abc123", apk))
        assertEquals("abc123.pdf", Types.typed("abc123", "Application/PDF; charset=binary"))
        assertEquals("v1.2.zip", Types.typed("v1.2", "application/zip"))
        assertEquals("Song 2.0.mp3", Types.typed("Song 2.0", "audio/mpeg"))
        assertEquals(".hidden.txt", Types.typed(".hidden", "text/plain"))
    }

    @Test
    fun a_scripts_name_gives_way_to_the_files_type() {
        assertEquals("download.zip", Types.typed("download.php", "application/zip"))
        assertEquals("get.mp4", Types.typed("get.ASPX", "video/mp4"))
        assertEquals("file.pdf", Types.typed("file.html", "application/pdf"))
        assertEquals("index.html", Types.typed("index.html", "text/html"))
    }

    @Test
    fun the_names_own_extension_is_kept() {
        assertEquals("movie.mkv", Types.typed("movie.mkv", "video/mp4"))
        assertEquals("setup.exe", Types.typed("setup.exe", "application/octet-stream"))
        assertEquals("archive.7z.001", Types.typed("archive.7z.001", "application/x-7z-compressed"))
        assertEquals("Report.PDF", Types.typed("Report.PDF", "application/pdf"))
        assertEquals("abc123", Types.typed("abc123", "application/octet-stream"))
        assertEquals("abc123", Types.typed("abc123", null))
        assertEquals("abc123", Types.typed("abc123", ""))
    }

    @Test
    fun ext_of_type_ignores_parameters_and_case() {
        assertEquals("mp4", Types.extOfType("video/mp4; codecs=avc1"))
        assertEquals("AppImage", Types.extOfType("application/x-appimage"))
        assertNull(Types.extOfType("application/octet-stream"))
        assertNull(Types.extOfType("application/x-unknown"))
    }

    @Test
    fun all_reserved_device_names() {
        for (n in listOf("CONIN$.txt", "conout$", "COM¹.log", "LPT³", "com9.txt", "nul")) {
            assertTrue(n, Naming.sanitize(n).startsWith("_"))
        }
        assertEquals("COMPUTER.txt", Naming.sanitize("COMPUTER.txt"))
    }

    @Test
    fun sanitize_makes_one_safe_name() {
        assertEquals("a_b_c", Naming.sanitize("a/b\\c"))
        assertEquals("what_", Naming.sanitize("what?"))
        assertEquals("download", Naming.sanitize("   ...  "))
        // A right-to-left override can't disguise an extension.
        assertEquals("invoicefdp.exe", Naming.sanitize("invoice‮fdp.exe"))
        assertEquals("trailing", Naming.sanitize("trailing. . "))
    }

    @Test
    fun long_names_are_clamped_keeping_the_extension() {
        val s = Naming.sanitize("a".repeat(400) + ".mp4")
        assertTrue(s.length <= Naming.MAX_NAME)
        assertTrue(s.endsWith(".mp4"))
    }

    @Test
    fun a_long_name_in_any_alphabet_fits_androids_file_systems() {
        // 255 bytes at most, the part's ending and a number included.
        fun fits(name: String) = "$name (999)".toByteArray().size + ".ddm.part".length <= 255 + 0
        for (letter in listOf("م", "电", "д", "🎬", "é", "a")) {
            val s = Naming.sanitize(letter.repeat(400) + ".mp4")
            assertTrue("$letter: ${s.toByteArray().size} bytes", fits(s))
            assertTrue(letter, s.endsWith(".mp4"))
            assertTrue("$letter: cut too short", s.toByteArray().size > 200)
            assertTrue("$letter: a letter cut in half", !s.contains('\uFFFD') && s == String(s.toByteArray()))
        }
        // One that fits stays as it is.
        assertEquals("電影".repeat(30) + ".mkv", Naming.sanitize("電影".repeat(30) + ".mkv"))
    }

    @Test
    fun half_a_letter_is_no_name() {
        assertEquals("film_.mp4", Naming.sanitize("film\uD83C.mp4"))
        assertEquals("film🎬.mp4", Naming.sanitize("film🎬.mp4"))
    }

    @Test
    fun the_servers_name_wins_then_the_address() {
        assertEquals("report.pdf", Naming.fileName("attachment; filename=\"report.pdf\"", "https://x.test/get?id=1"))
        assertEquals("naïve.txt", Naming.fileName("attachment; filename=\"fallback.txt\"; filename*=UTF-8''na%C3%AFve.txt", "https://x.test/a"))
        assertEquals("file name.zip", Naming.fileName(null, "https://x.test/dl/file%20name.zip?token=abc"))
        assertEquals("passwd", Naming.fileName("attachment; filename=\"../../etc/passwd\"", "https://x.test/"))
        assertEquals("download", Naming.fileName(null, "https://x.test/"))
    }

    @Test
    fun disposition_is_read_as_browsers_do() {
        assertEquals("a;b.txt", Naming.dispositionName("attachment; filename=\"a;b.txt\""))
        assertEquals("plain.txt", Naming.dispositionName("attachment; filename=plain.txt"))
        assertEquals("q\"uote.txt", Naming.dispositionName("attachment; filename=\"q\\\"uote.txt\""))
        // An empty filename* doesn't hide the plain name; a bad charset falls back to it.
        assertEquals("x.txt", Naming.dispositionName("attachment; filename*=UTF-8''; filename=x.txt"))
        assertEquals("y.txt", Naming.dispositionName("attachment; filename*=KOI8-R''abc; filename=y.txt"))
        assertEquals("café.txt", Naming.dispositionName("attachment; filename*=iso-8859-1''caf%E9.txt"))
        // Percent-encoded UTF-8 in a plain name is decoded (as Chromium does); ASCII stays.
        assertEquals("ñ.txt", Naming.dispositionName("attachment; filename=\"%C3%B1.txt\""))
        assertEquals("100%25.txt", Naming.dispositionName("attachment; filename=\"100%25.txt\""))
        // Seen in the wild: no type before the parameters.
        assertEquals("z.bin", Naming.dispositionName("filename=z.bin"))
        assertNull(Naming.dispositionName("inline"))
    }

    @Test
    fun duplicates_are_numbered() {
        val taken = setOf("song.mp3", "song (1).mp3")
        assertEquals("Song (2).mp3", Naming.unique("Song.mp3") { it in taken })
        assertEquals("Other.mp3", Naming.unique("Other.mp3") { it in taken })
        assertEquals("noext (1)", Naming.unique("noext") { it == "noext" })
    }
}
