package ke.co.kavangi.dannex.video

import ke.co.kavangi.dannex.core.SiteCookies
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** Addresses, words, subtitles, what the reader is asked, unpacking and signatures. */
class SmallPartsTest {
    @get:Rule
    val tmp = TemporaryFolder()

    @Test
    fun addresses_as_lists_write_them() {
        val base = "https://a.example/x/y/list.m3u8?q=1#f"
        assertEquals("https://a.example/x/y/1.ts", Address.join(base, "1.ts"))
        assertEquals("https://a.example/x/1.ts?k=/../z", Address.join(base, "../1.ts?k=/../z"))
        assertEquals("https://a.example/1.ts", Address.join(base, "/1.ts"))
        assertEquals("https://b.example/1.ts", Address.join(base, "//b.example/1.ts"))
        assertEquals("http://b.example/1.ts", Address.join(base, "http://b.example/1.ts"))
        assertEquals("https://a.example/x/y/list.m3u8?z=2", Address.join(base, "?z=2"))
        // A site's own spelling stays: brackets and bars aren't changed.
        assertEquals("https://a.example/x/y/a|b[1].ts", Address.join(base, "a|b[1].ts"))
    }

    @Test
    fun sites_and_their_hosts() {
        assertTrue(SiteCookies.goWith("https://example.com/p", "https://media.example.com/v"))
        assertTrue(SiteCookies.goWith("https://www.example.com/p", "https://www.example.com/v"))
        // Two people's sites under one name aren't one site, whatever the first is called.
        assertFalse(SiteCookies.goWith("https://m.github.io/p", "https://alice.github.io/v"))
        assertFalse(SiteCookies.goWith("https://www.github.io/p", "https://alice.github.io/v"))
        assertFalse(SiteCookies.goWith("https://bob.pages.dev/p", "https://alice.pages.dev/v"))
        // What was given over a secure connection never goes over an open one.
        assertFalse(SiteCookies.goWith("https://example.com/p", "http://example.com/v"))
        assertTrue(SiteCookies.goWith("http://example.com/p", "https://example.com/v"))
        assertFalse(SiteCookies.goWith("https://example.com/p", "https://example.com.evil.net/v"))
        assertFalse(SiteCookies.goWith("https://example.com/p", "https://notexample.com/v"))
        assertEquals("a.example", Address.host("https://user:x@A.example:8443/p"))
        assertFalse(Address.valid("file:///etc/hosts"))
        assertFalse(Address.valid("https://a.example/\n--exec"))
        assertTrue(Address.valid("https://a.example/?q=ü"))
    }

    @Test
    fun a_streams_pieces_on_another_site_get_no_cookies() {
        val asking = Asking("DDM", mapOf("Authorization" to "Bearer x", "Origin" to "https://a.example", "referer" to "https://a.example/watch?v=1"), "sid=1", null, "https://a.example/list.m3u8")
        fun of(url: String) = asking.request(url).headers
        val own = of("https://media.a.example/1.ts")
        assertEquals(listOf("sid=1", "Bearer x", "https://a.example/"), listOf(own["Cookie"], own["Authorization"], own["Referer"]))
        assertEquals("https://a.example/watch?v=1", of("https://a.example/1.ts")["Referer"])
        val other = of("https://cdn.example/1.ts")
        assertEquals(listOf(null, null, "https://a.example/", "https://a.example"), listOf(other["Cookie"], other["Authorization"], other["Referer"], other["Origin"]))
        // Nor over an open connection.
        assertNull(of("http://a.example/1.ts")["Cookie"])
    }

    @Test
    fun one_video_has_one_key() {
        val k = Address.key("https://www.youtube.com/watch?v=abc&list=PL1&t=9")
        assertEquals(k, Address.key("https://youtu.be/abc?si=x"))
        assertEquals(k, Address.key("https://m.youtube.com/shorts/abc#ddm-v1080mp4"))
        assertFalse(k == Address.key("https://youtu.be/abd"))
        assertEquals(Address.key("https://vimeo.com/1/"), Address.key("http://www.vimeo.com/1"))
        assertEquals("https://www.youtube.com/playlist?list=PL1", Address.listOf("https://www.youtube.com/watch?v=abc&list=PL1"))
        assertNull(Address.listOf("https://www.youtube.com/watch?v=abc&list=RDabc"))
        assertNull(Address.listOf("https://example.com/?list=PL1"))
    }

    @Test
    fun what_the_reader_is_asked() {
        val a = Asks.look("https://a.example/v?x=1&y=2", "/lib/js", "/c/jar", "UA 1", "https://a.example/", null, 101, 200)
        // The address last, after the end of the options: nothing in it is taken for one.
        assertEquals(listOf("--", "https://a.example/v?x=1&y=2"), a.takeLast(2))
        assertTrue(a.containsAll(listOf("--ignore-config", "--no-exec", "--no-plugin-dirs", "--no-cache-dir")))
        assertEquals("101:200", a[a.indexOf("--playlist-items") + 1])
        assertEquals("quickjs:/lib/js", a[a.indexOf("--js-runtimes") + 1])
        assertThrows(IllegalArgumentException::class.java) { Asks.look("--exec=x", "/lib/js") }
        assertFalse("--user-agent" in Asks.look("https://a.example/", "/js", userAgent = "a\nb"))
        val jar = Asks.cookieFile("https://a.example/p", "sid=1=2; bad; n=v")!!
        assertEquals(listOf("# Netscape HTTP Cookie File", ".a.example\tTRUE\t/\tTRUE\t0\tsid\t1=2", ".a.example\tTRUE\t/\tTRUE\t0\tn\tv"), jar.trim().lines())
        assertNull(Asks.cookieFile("https://a.example/", "none"))
        assertTrue("\tFALSE\t0\tsid\t1" in Asks.cookieFile("http://a.example/", "sid=1")!!)
        assertFalse("\t.github.io\t" in "\t" + Asks.cookieFile("https://m.github.io/", "sid=1")!!.replace("\n", "\t"))
    }

    @Test
    fun errors_become_kinds_and_plain_words() {
        fun of(s: String) = Failures.of("WARNING: x\n$s\n")
        assertEquals(Why.PROTECTED, of("ERROR: [Site] 1: This video is DRM protected").why)
        assertEquals(Why.SIGN_IN, of("ERROR: [youtube] a: Private video. Sign in if you've been granted access to this video. Use --cookies-from-browser or --cookies for the authentication.").why)
        assertEquals(Why.BLOCKED, of("ERROR: [youtube] a: Sign in to confirm you're not a bot").why)
        assertEquals(Why.NOT_YET, of("ERROR: [youtube] a: This live event will begin in 2 hours.").why)
        assertEquals(Why.GONE, of("ERROR: [youtube] a: Video unavailable. This video has been removed by the uploader").why)
        assertEquals(Why.COUNTRY, of("ERROR: [youtube] a: Video unavailable. The uploader has not made this video available in your country").why)
        assertEquals(Why.NONE, of("ERROR: Unsupported URL: https://a.example/").why)
        assertEquals(Why.NONE, of("ERROR: [youtube] a: Requested format is not available. Use --list-formats for a list of available formats").why)
        assertEquals(Why.NETWORK, of("ERROR: [generic] Unable to download webpage: <urlopen error [Errno 7] No address associated with hostname>").why)
        assertEquals(Why.TOOLS, Failures.of("Traceback (most recent call last):\n  File x\nImportError: libz.so not found").why)
        assertEquals(Why.OTHER, Failures.of("").why)
        val long = listOf(
            "ERROR: [youtube] a: Boom; please report this issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template. Confirm you are on the latest version using  yt-dlp -U",
            "ERROR: yt-dlp failed: ffmpeg is not installed. Please use --abort-on-error",
        )
        for (s in long) {
            val w = of(s).words.orEmpty()
            for (n in listOf("yt-dlp", "ffmpeg", "--", "github", "youtube]")) assertFalse("$n in: $w", n in w)
            assertTrue(w.isNotBlank())
        }
    }

    @Test
    fun rolling_captions_are_said_once() {
        val vtt = """
            WEBVTT
            Kind: captions

            00:00:01.000 --> 00:00:03.000 align:start position:0%
            hello<00:00:01.500><c> there</c>

            00:00:03.000 --> 00:00:03.010 align:start position:0%
            hello there

            00:00:03.010 --> 00:00:05.000 align:start position:0%
            hello there
            general &amp; friends

            01:00:00.000 --> 01:00:01.000
            late
        """.trimIndent()
        val srt = Subtitles.srt(vtt)!!
        assertEquals(1, Regex("hello there").findAll(srt).count())
        assertTrue(srt.startsWith("1\r\n00:00:01,000 --> 00:00:03,010\r\nhello there\r\n\r\n2\r\n"))
        assertTrue("general & friends" in srt)
        // Only a part: its clock begins there.
        val part = Subtitles.srt(vtt, 3_600_000, 0)!!
        assertEquals("1\r\n00:00:00,000 --> 00:00:01,000\r\nlate\r\n\r\n", part)
        assertNull(Subtitles.srt("WEBVTT\n\n"))
    }

    @Test
    fun subtitles_of_a_language_whatever_its_code() {
        fun s(code: String, auto: Boolean, url: String = "https://a.example/$code") = PageSubtitle(code, code, auto, listOf(PageSubtitle.File("vtt", url)))
        val all = listOf(s("en-GB", false), s("de", true), s("de-orig", true), s("fr", true, "https://a.example/?tlang=fr"))
        assertEquals("en-GB", Subtitles.pick(all, "en")?.code)
        assertEquals("de-orig", Subtitles.pick(all, "de")?.code)
        assertEquals("de", Subtitles.pick(all, "auto:de")?.code)
        // A machine's translation isn't what was asked for.
        assertNull(Subtitles.pick(all, "fr"))
        assertNull(Subtitles.pick(all, "sw"))
    }

    @Test
    fun what_bytes_are() {
        val ts = ByteArray(188 * 4) { if (it % 188 == 0) 0x47 else 0 }
        assertEquals(Kind.TS, Content.kindOf(ts))
        assertEquals(Kind.MP4, Content.kindOf(byteArrayOf(0, 0, 0, 24) + "ftypisom".toByteArray()))
        assertEquals(Kind.WEBM, Content.kindOf(byteArrayOf(0x1a, 0x45, 0xdf.toByte(), 0xa3.toByte())))
        assertEquals(Kind.ADTS, Content.kindOf(byteArrayOf(0xff.toByte(), 0xf1.toByte(), 0x50, 0)))
        assertEquals(Kind.UNKNOWN, Content.kindOf("hello".toByteArray()))
        // A picture's header before the media is cut off; nothing else is.
        val png = byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47, 1, 2, 3, 4, 5)
        fun clean(b: ByteArray): ByteArray {
            val out = ByteArrayOutputStream()
            val c = Content.Cleaner(out)
            b.toList().chunked(100).forEach { c.write(it.toByteArray(), 0, it.size) }
            c.end()
            return out.toByteArray()
        }
        assertArrayEquals(ts, clean(png + ts))
        assertArrayEquals(ts, clean(ts))
        assertArrayEquals("plain words".toByteArray(), clean("plain words".toByteArray()))
    }

    private fun zip(vararg files: Pair<String, String>): ByteArray {
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { z ->
            for ((name, text) in files) {
                z.putNextEntry(ZipEntry(name))
                z.write(text.toByteArray())
                z.closeEntry()
            }
        }
        return out.toByteArray()
    }

    @Test
    fun unpacking_stays_in_its_folder() {
        val to = tmp.newFolder()
        // One made to be run: a line naming its program comes first.
        val f = tmp.newFile().apply { writeBytes("#!/usr/bin/env python3\n".toByteArray() + zip("a/b.txt" to "hi", "c" to "there")) }
        Unpack.zip(f.inputStream(), File(to, "x"), 1_000)
        assertEquals("hi", File(to, "x/a/b.txt").readText())
        f.writeBytes(zip("../out" to "no"))
        assertThrows(IOException::class.java) { Unpack.zip(f.inputStream(), File(to, "y"), 1_000) }
        assertFalse(File(to, "out").exists())
        f.writeBytes(zip("big" to "x".repeat(2_000)))
        assertThrows(IOException::class.java) { Unpack.zip(f.inputStream(), File(to, "z"), 1_000) }
        f.writeText("not a zip at all")
        assertThrows(IOException::class.java) { Unpack.zip(f.inputStream(), File(to, "w"), 1_000) }
    }

    @Test
    fun a_release_is_taken_only_with_its_makers_signature() {
        val sums = javaClass.getResource("/video/SHA2-256SUMS")!!.readBytes()
        val sig = javaClass.getResource("/video/SHA2-256SUMS.sig")!!.readBytes()
        val key = File("src/main/res/raw/reader_release_key.asc").readBytes()
        assertTrue(OpenPgp.signed(sums, sig, key))
        assertFalse(OpenPgp.signed(sums + 10, sig, key))
        assertFalse(OpenPgp.signed(sums.copyOf().also { it[0] = (it[0] + 1).toByte() }, sig, key))
        assertFalse(OpenPgp.signed(sums, sig.copyOf().also { it[it.size - 3] = (it[it.size - 3] + 1).toByte() }, key))
        assertFalse(OpenPgp.signed(sums, ByteArray(0), key))
        assertFalse(OpenPgp.signed(sums, sig, ByteArray(40)))
        assertNotNull(ToolUpdates.sumOf(String(sums)))
        assertNull(ToolUpdates.sumOf("abc  yt-dlp\n"))
    }

    @Test
    fun versions_compared_as_numbers() {
        assertTrue(Tools.newer("2026.12.12", "2026.9.30"))
        assertTrue(Tools.newer("2026.12.12.1", "2026.12.12"))
        assertFalse(Tools.newer("2026.12.12", "2026.12.12"))
        assertFalse(Tools.newer("../x", "2026.12.12"))
    }

    @Test
    fun a_choice_is_kept_and_found_again() {
        val w = Wanted(Wanted.VIDEO, 720, main = "136", sound = "140", subtitles = listOf("auto:en"), from = 1_000, to = 5_000, signedIn = true)
        assertEquals(w, Wanted.of(w.encode()))
        assertTrue(w.part)
        assertNull(Wanted.of("{"))
        assertNull(Wanted.of(null))
        assertEquals("https://a.example/v", VideoDesk.plain("https://a.example/v#ddm-v1080mp4-0-5000-n2"))
        assertEquals("https://a.example/v#t=4", VideoDesk.plain("https://a.example/v#t=4&ddm-am4a"))
        assertEquals(5_000L, Planner.partOf(10_000, 100.0, 10_000, 60_000))
    }

    @Test
    fun remembered_choices_are_few_and_survive() {
        val f = File(tmp.newFolder(), "last.json")
        Remembered(f).keep("YouTube", LastChoice(Wanted.SOUND, ext = "opus", at = 1))
        assertEquals("opus", Remembered(f).of("YouTube")?.ext)
        assertNull(Remembered(f).of("Vimeo"))
        // Clearing what was opened since a time takes the sites of that time along.
        Remembered(f).keep("Vimeo", LastChoice(at = 5))
        Remembered(f).forget(since = 5)
        assertNull(Remembered(f).of("Vimeo"))
        assertEquals("opus", Remembered(f).of("YouTube")?.ext)
        Remembered(f).forget()
        assertFalse(f.exists())
        f.writeText("broken")
        assertNull(Remembered(f).of("YouTube"))
    }
}
