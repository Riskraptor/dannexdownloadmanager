package ke.co.kavangi.dannex.ui.phone

import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.Segment
import ke.co.kavangi.dannex.ui.joinParts
import ke.co.kavangi.dannex.ui.shots.FakeData
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.text.Collator
import java.util.Locale

/** The Downloads page's chips, search, order and sums. */
class ListRulesTest {
    private val gb = 1L shl 30
    private val names = Collator.getInstance(Locale.ENGLISH)

    private fun e(id: Long, name: String, state: DownloadState = DownloadState.DONE, size: Long = 100, done: Long = size, live: Live? = null, url: String = "https://files.example.org/$id") =
        Entry.Download(DownloadEntity(id = id, url = url, fileName = name, dir = "/", state = state, size = size, done = done, addedAt = id), live)

    @Test
    fun each_chip_counts_its_own() {
        val c = counts(FakeData.downloads)
        assertEquals(7, c[Filter.ALL])
        assertEquals(5, c[Filter.UNFINISHED])
        assertEquals(1, c[Filter.FAILED])
        assertEquals(2, c[Filter.DONE])
        assertEquals(1, c[Filter.TORRENTS])
        assertEquals(1, c[Filter.VIDEOS])
        assertEquals("a paper and two archives, the disk image among them", 3, c[Filter.DOCUMENTS])
        // Unfinished and finished are everything there is.
        assertEquals(c[Filter.ALL], c[Filter.UNFINISHED]!! + c[Filter.DONE]!!)
        // While searching, what the search finds.
        val found = counts(FakeData.downloads, "bunny")
        assertEquals(1, found[Filter.ALL])
        assertEquals(1, found[Filter.VIDEOS])
        assertEquals(0, found[Filter.DOCUMENTS])
    }

    @Test
    fun a_lines_parts_keep_their_figures_beside_their_units() {
        val n = '\u00A0'
        assertEquals("3${n}downloading$n· 899${n}MB of 11${n}GB$n· 30${n}min left", listOf("3 downloading", "", "899 MB of 11 GB", "30 min left").joinParts())
        // Any language's digits.
        assertEquals("\u0663${n}\u0642", listOf("\u0663 \u0642").joinParts())
    }

    @Test
    fun the_search_takes_every_word_from_the_name_or_the_site() {
        val it = e(1, "Big Buck Bunny 1080p.mp4", url = "https://user:pass@download.blender.org/peach/secret-folder/x.mp4")
        assertTrue(matches(it, ""))
        assertTrue(matches(it, "bunny BIG"))
        assertTrue("its site", matches(it, "blender 1080"))
        assertFalse(matches(it, "bunny 720"))
        assertFalse("not what else stands in the address", matches(it, "secret-folder"))
        assertFalse(matches(it, "user:pass"))
    }

    @Test
    fun names_are_in_the_language_s_order_and_numbers_by_their_value() {
        val list = listOf(e(1, "Part 10"), e(2, "part 2"), e(3, "Äpfel"), e(4, "Zebra"), e(5, "Part 03"))
        assertEquals(listOf("Äpfel", "part 2", "Part 03", "Part 10", "Zebra"), inOrder(list, ListSort.NAME, false, names = names).map { it.title })
        assertEquals(listOf("Zebra", "Part 10", "Part 03", "part 2", "Äpfel"), inOrder(list, ListSort.NAME, true, names = names).map { it.title })
    }

    @Test
    fun by_date_size_and_speed() {
        val a = e(1, "a", size = 5)
        val b = e(2, "b", DownloadState.RUNNING, size = -1, done = 3)
        val c = e(3, "c", DownloadState.PAUSED, size = 9)
        assertEquals(listOf(3L, 2L, 1L), inOrder(listOf(a, b, c), ListSort.ADDED, false).map { it.addedAt })
        assertEquals(listOf(1L, 2L, 3L), inOrder(listOf(a, b, c), ListSort.ADDED, true).map { it.addedAt })
        assertEquals("a size nobody said comes last", listOf("c", "a", "b"), inOrder(listOf(a, b, c), ListSort.SIZE, false).map { it.title })
        assertEquals("what runs first, then what waits, then what is done", listOf("b", "c", "a"), inOrder(listOf(a, b, c), ListSort.SPEED, false, mapOf("d2" to 10L)).map { it.title })
    }

    @Test
    fun the_sums_are_of_what_isnt_finished() {
        val t = Totals.of(
            listOf(
                e(1, "a", DownloadState.RUNNING, size = 10 * gb, done = gb, live = Live(2 * gb, 10 * gb, 500, 4)),
                e(2, "b", DownloadState.PAUSED, size = gb, done = 0),
                e(3, "c", DownloadState.QUEUED, size = -1, done = 7),
                e(4, "d", DownloadState.ERROR, size = gb, done = gb / 2),
                e(5, "e", DownloadState.DONE, size = 50 * gb),
            ),
        )
        assertEquals(Totals(running = 1, waiting = 1, paused = 1, failed = 1, speed = 500, size = 12 * gb, done = 2 * gb + gb / 2), t)
        assertEquals(4, t.unfinished)
        assertEquals(12 * gb - 2 * gb - gb / 2, t.left)
    }

    @Test
    fun free_space_is_said_when_it_is_low() {
        assertNull(lowSpace(20 * gb, left = 5 * gb))
        assertEquals("what is still to come doesn't fit", 4 * gb, lowSpace(4 * gb, left = 5 * gb))
        assertEquals("nearly full", gb / 2, lowSpace(gb / 2, left = 0))
        assertNull("not known", lowSpace(-1, left = 5 * gb))
    }

    @Test
    fun letters_stand_for_types_without_a_picture_of_their_own() {
        assertEquals("PDF", typeLetters("report.pdf"))
        assertEquals("ZIP", typeLetters("a.b.zip"))
        assertEquals("ISO", typeLetters("ubuntu.iso"))
        assertNull(typeLetters("film.mp4"))
        assertNull(typeLetters("song.mp3"))
        assertNull(typeLetters("app.apk"))
        assertNull("no type", typeLetters("README"))
        assertNull("a number is no type", typeLetters("backup.001"))
    }

    @Test
    fun the_bar_shows_stretches_not_every_part() {
        val parts = listOf(Segment(0, 24, 25), Segment(25, 49, 10), Segment(50, 74, 25))
        assertEquals(listOf(Stretch(0f, 0.35f, true), Stretch(0.5f, 0.75f, false)), stretches(parts, 100))
        assertEquals(listOf(Stretch(0f, 1f, false)), stretches(listOf(Segment(0, 49, 50), Segment(50, 99, 50)), 100))
        assertEquals("its size isn't known", emptyList<Stretch>(), stretches(parts, -1))
    }

    @Test
    fun a_site_is_read_from_an_address() {
        assertEquals("example.org", hostOf("https://www.example.org:8080/a/b?c=d"))
        assertEquals("example.org", hostOf("http://me@example.org"))
        assertEquals("", hostOf("magnet:?xt=urn:btih:abc"))
    }
}
