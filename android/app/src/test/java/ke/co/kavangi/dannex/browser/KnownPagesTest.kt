package ke.co.kavangi.dannex.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.util.concurrent.TimeUnit

/** What the browser remembers: suggestions while typing, the sites opened most, bookmarks as a file, the tabs of the last time. */
class KnownPagesTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val now = TimeUnit.DAYS.toMillis(20_000)
    private fun ago(days: Long) = now - TimeUnit.DAYS.toMillis(days)

    // ---- suggestions ------------------------------------------------------------------------------

    private val known = listOf(
        Known("https://news.example.org/", "The News", ago(1), 20),
        Known("https://news.example.org/sport/final", "The final: a report", ago(1), 2),
        Known("https://films.example/", "Open films", ago(40), 3),
        Known("https://example.net/recipes", "Recipes for new cooks", ago(2), 1),
        Known("https://films.example/", "Open films", 0, 0, bookmark = true),
    )

    @Test
    fun the_site_itself_comes_before_its_pages() {
        val s = Suggestions.of("news", known, now)
        assertEquals("https://news.example.org/", s.first().url)
        assertTrue(s.any { it.url.endsWith("/sport/final") })
    }

    @Test
    fun every_word_must_be_in_it() {
        assertEquals(listOf("https://news.example.org/sport/final"), Suggestions.of("news final", known, now).map { it.url })
        assertEquals(emptyList<Known>(), Suggestions.of("news zebra", known, now))
        assertEquals(emptyList<Known>(), Suggestions.of("  ", known, now))
    }

    @Test
    fun a_bookmarked_page_is_offered_once_and_marked() {
        val s = Suggestions.of("https://www.films", known, now)
        assertEquals(1, s.size)
        assertTrue(s.single().bookmark)
    }

    @Test
    fun sites_opened_most_lately_come_first_and_bookmarked_ones_are_left_out() {
        val top = TopSites.of(known, now, 8, without = setOf("films.example"))
        assertEquals(listOf("news.example.org"), top.map { it.host })
        assertEquals("The News", top.single().title)
        assertEquals(22, top.single().visits)
        // Opened much, but long ago: after one of this week.
        val two = TopSites.of(listOf(Known("https://old.example/", "Old", ago(70), 30), Known("https://fresh.example/a", "A", ago(1), 5)), now, 8)
        assertEquals(listOf("fresh.example", "old.example"), two.map { it.host })
        assertEquals("https://fresh.example/", two.first().url)
    }

    // ---- bookmarks --------------------------------------------------------------------------------

    @Test
    fun bookmarks_go_out_and_come_back_the_same() {
        val tree = listOf(
            Kept("Films & \"more\"", null, 1_700_000_000_000, listOf(Kept("A <b> film", "https://films.example/?a=1&b=2", 1_700_000_001_000), Kept("Deeper", null, 0, listOf(Kept("ü", "http://example.org/ü"))))),
            Kept("Top", "https://example.org/"),
        )
        val back = BookmarkHtml.read(BookmarkHtml.write(tree, "Bookmarks"))
        assertEquals(tree, back)
        assertEquals(3, back.sumOf { it.count() })
    }

    @Test
    fun another_browsers_file_is_read() {
        // As browsers write it: no closing tags for DT, icons, lower case here and there.
        val html = """<!DOCTYPE NETSCAPE-Bookmark-file-1>
            <TITLE>Bookmarks</TITLE><H1>Bookmarks</H1>
            <DL><p>
                <DT><H3 ADD_DATE="1600000000" PERSONAL_TOOLBAR_FOLDER="true">Bar</H3>
                <DL><p>
                    <DT><A HREF="https://example.org/" ADD_DATE="1600000001" ICON="data:image/png;base64,AAAA">Ex&#97;mple &amp; co</A>
                    <DT><a href="javascript:void(0)">A script</a>
                    <DT><A HREF="https://nameless.example/"></A>
                </DL><p>
                <DT><A HREF="place:sort=8">Recent</A>
            </DL>"""
        val back = BookmarkHtml.read(html)
        assertEquals(1, back.size)
        val bar = back.single()
        assertEquals("Bar", bar.title)
        assertEquals(1_600_000_000_000, bar.addedAt)
        assertEquals(listOf("Example & co", "nameless.example"), bar.inside.map { it.title })
    }

    @Test
    fun what_is_no_bookmarks_file_gives_none() {
        assertEquals(emptyList<Kept>(), BookmarkHtml.read("a shopping list"))
        assertEquals(emptyList<Kept>(), BookmarkHtml.read("<DL><DL><DL><A HREF=\"https://cut.example"))
        // A file cut off in the middle keeps what came before.
        assertEquals(1, BookmarkHtml.read("<DL><H3>F</H3><DL><A HREF=\"https://a.example/\">A</A><DT><A HREF=\"https://b.example/\">B").sumOf { it.count() })
        // Deeper than anyone nests them: no endless depth, nothing lost.
        val deep = "<DL>".repeat(5_000) + "<A HREF=\"https://a.example/\">A</A>"
        assertEquals(1, BookmarkHtml.read(deep).sumOf { it.count() })
    }

    // ---- tabs -------------------------------------------------------------------------------------

    @Test
    fun tabs_come_back_as_they_were() {
        val store = TabStore(tmp.root.resolve("browser/tabs.json"))
        assertEquals(TabsRecord(), store.read())
        val r = TabsRecord(
            tabs = listOf(TabRecord(1, "https://example.org/", "Example", null, 5), TabRecord(2, "https://films.example/a", "A", 1, 9)), current = 2,
            closed = listOf(TabRecord(3, "https://gone.example/", "Gone")),
        )
        store.write(r)
        assertEquals(r, store.read())
    }

    @Test
    fun a_broken_file_of_tabs_is_no_tabs_and_only_pages_come_back() {
        val file = tmp.newFile("tabs.json")
        file.writeText("{ not json")
        assertEquals(TabsRecord(), TabStore(file).read())
        file.writeText("""{"tabs":[{"id":1,"url":"javascript:alert(1)"},{"id":2,"url":"https://example.org/","new":true},{"id":2,"url":"https://twice.example/"}],"current":1,"later":{}}""")
        val r = TabStore(file).read()
        assertEquals(listOf("https://example.org/"), r.tabs.map { it.url })
        assertEquals(null, r.current)
    }

    @Test
    fun very_many_tabs_keep_the_ones_looked_at_last() {
        val file = tmp.root.resolve("many.json")
        val all = (1L..500).map { TabRecord(it, "https://example.org/$it", at = it) }
        TabStore(file).write(TabsRecord(all, current = 1))
        val back = TabStore(file).read()
        assertTrue(back.tabs.size <= TabStore.MAX_TABS)
        assertTrue(back.tabs.any { it.id == 500L })
    }

    @Test
    fun closing_a_tab_shows_the_one_it_came_from_else_its_neighbour() {
        assertEquals(1L, TabOrder.after(3, 1, listOf(1, 2, 3, 4)))
        assertEquals(4L, TabOrder.after(3, null, listOf(1, 2, 3, 4)))
        assertEquals(3L, TabOrder.after(4, 99, listOf(1, 2, 3, 4)))
        assertEquals(null, TabOrder.after(1, null, listOf(1)))
        // A tab opened from another stands right after it and those it opened before.
        assertEquals(3, TabOrder.place(1, listOf(1L to null, 5L to 1L, 6L to 1L, 2L to null)))
        assertEquals(2, TabOrder.place(null, listOf(1L to null, 2L to null)))
    }
}
