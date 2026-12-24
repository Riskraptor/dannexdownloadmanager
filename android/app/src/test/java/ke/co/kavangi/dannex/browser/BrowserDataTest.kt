package ke.co.kavangi.dannex.browser

import android.app.Application
import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The browser's own database and settings: history by day, bookmarks in folders, what was chosen for a site. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class BrowserDataTest {
    private val db = BrowserDb.inMemory(ApplicationProvider.getApplicationContext())
    private val scope = CoroutineScope(Dispatchers.Default + Job())

    @After
    fun down() {
        scope.cancel()
        db.close()
    }

    @Test
    fun a_page_is_in_a_days_history_once_however_often_it_was_opened() = runBlocking {
        val h = db.history()
        h.visit("https://example.org/", "Example", day = 10, at = 100)
        h.visit("https://example.org/", "", day = 10, at = 200)
        h.visit("https://example.org/", "Example", day = 11, at = 300)
        val all = h.observe(10).first()
        assertEquals(listOf(300L to 1, 200L to 2), all.map { it.at to it.count })
        assertEquals("its title stays when it has none yet", "Example", all[1].title)
        val known = h.pages(0, 10).single()
        assertEquals(3, known.count)
        assertEquals(300, known.at)
        assertFalse(known.bookmark)
    }

    @Test
    fun history_is_searched_by_the_very_signs_typed() = runBlocking {
        val h = db.history()
        h.visit("https://example.org/100%25", "100% sure", 1, 1)
        h.visit("https://example.org/1000", "1000 songs", 1, 2)
        h.visit("https://example.org/a_b", "a_b", 1, 3)
        h.visit("https://example.org/axb", "axb", 1, 4)
        assertEquals(listOf("100% sure"), h.search(BrowserDb.like("100%"), 9).first().map { it.title })
        assertEquals(listOf("a_b"), h.search(BrowserDb.like("a_b"), 9).first().map { it.title })
        assertEquals(listOf("a_b"), h.matching(BrowserDb.like("A_B"), 9).map { it.title })
        assertEquals("\\\\x", BrowserDb.like(" \\x "))
    }

    @Test
    fun history_is_cleared_by_time() = runBlocking {
        val h = db.history()
        for (i in 1L..5L) h.visit("https://example.org/$i", "$i", i, i * 100)
        h.clearSince(400)
        assertEquals(listOf("3", "2", "1"), h.observe(9).first().map { it.title })
        h.clearBefore(200)
        assertEquals(listOf("3", "2"), h.observe(9).first().map { it.title })
        h.clearSince(0)
        assertTrue(h.observe(9).first().isEmpty())
    }

    @Test
    fun bookmarks_come_in_with_their_folders_and_a_folder_goes_with_all_in_it() = runBlocking {
        val b = db.bookmarks()
        val tree = listOf(Kept("Films", null, 5, listOf(Kept("Deep", null, 0, listOf(Kept("Two", "https://two.example/"))), Kept("One", "https://one.example/"))), Kept("Top", "https://top.example/"))
        assertEquals(3, b.add(tree, 0))
        assertEquals(tree, BookmarkDao.tree(b.all()))
        assertTrue("folders first", b.observe().first().let { l -> l.takeWhile { it.isFolder }.size == 2 && l.count { it.isFolder } == 2 })
        val films = b.all().single { it.title == "Films" }
        val gone = b.remove(films.id)
        assertEquals(4, gone.size)
        assertEquals(listOf("Top"), b.all().map { it.title })
        assertNull(b.find("https://two.example/"))
        // Undo puts each back where it was.
        b.putAll(gone)
        assertEquals(tree, BookmarkDao.tree(b.all()).sortedByDescending { it.isFolder })
        assertEquals(2, b.nextPlace(0))
    }

    @Test
    fun what_is_chosen_for_a_site_stays_and_a_plain_site_leaves_no_row() = runBlocking {
        val sites = Sites(db.sites(), scope)
        sites.change("example.org", false) { it.copy(desktop = true, camera = true) }
        assertTrue(sites.of("example.org", false).desktop)
        withTimeout(5_000) { while (db.sites().observe().first().isEmpty()) delay(10) }
        // A private tab sees how the site is shown, and asks anew for what it may use.
        assertTrue(sites.of("example.org", true).desktop)
        assertNull(sites.of("example.org", true).camera)
        sites.change("example.org", true) { it.copy(shieldDown = true) }
        assertFalse(sites.of("example.org", false).shieldDown)
        sites.forgetPrivate()
        assertFalse(sites.of("example.org", true).shieldDown)
        sites.change("example.org", false) { it.copy(desktop = false, camera = null) }
        withTimeout(5_000) { while (db.sites().observe().first().isNotEmpty()) delay(10) }
        sites.change("", false) { it.copy(desktop = true) }
        assertTrue(sites.all.value.isEmpty())
    }

    @Test
    fun what_the_shield_stopped_is_told_for_a_week() = runBlocking {
        val s = db.stopped()
        s.add(1, 5)
        s.add(8, 2)
        s.add(8, 3)
        assertEquals(5, s.since(1).first())
        s.forget(5)
        assertEquals(5, s.since(0).first())
    }

    @Test
    fun settings_are_read_as_they_were_written_and_odd_ones_come_back_within_reason() {
        val s = BrowserSettings(
            engine = SearchEngine.BRAVE, suggest = false, shield = false, shieldHides = false, darkPages = true, textSize = 130, history = false,
            historyDays = 7, keepTabs = false, forgetSites = true, tabsAsList = true, listsAt = 77,
        )
        val p = mutablePreferencesOf()
        assertEquals(BrowserSettings(), BrowserSettingsStore.read(p))
        BrowserSettingsStore.write(p, s)
        assertEquals(s, BrowserSettingsStore.read(p))
        BrowserSettingsStore.write(p, s.copy(textSize = 9_000, historyDays = -5))
        p[stringPreferencesKey("engine")] = "gone"
        val odd = BrowserSettingsStore.read(p)
        assertEquals(300, odd.textSize)
        assertEquals(0, odd.historyDays)
        assertEquals(SearchEngine.DUCKDUCKGO, odd.engine)
        assertEquals("when the lists came is no setting", BrowserSettings(listsAt = 77), s.reset())
    }
}
