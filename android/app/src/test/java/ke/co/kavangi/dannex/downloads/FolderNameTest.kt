package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.Settings
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The folder said before a download starts is the one it is saved in. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class FolderNameTest {
    private val storage = Storage(ApplicationProvider.getApplicationContext<Context>())

    private fun tree(path: String) = "content://com.android.externalstorage.documents/tree/primary%3A" + path.replace("/", "%2F")

    @Test
    fun the_phones_own_folders() {
        assertEquals("Download/Dannex", storage.folderName(Settings(), "a.zip"))
        assertEquals("Download/Dannex", storage.folderName(Settings(), "film.mp4"))
        val sorted = Settings(sortByKind = true)
        assertEquals("Movies/Dannex", storage.folderName(sorted, "film.mp4"))
        assertEquals("Download/Dannex", storage.folderName(sorted, "a.zip"))
        assertEquals("Download/Dannex", storage.folderName(sorted, "film.mp4", torrent = true))
    }

    @Test
    fun the_picked_ones() {
        val s = Settings(
            folderUri = tree("Files"), folderLabel = "Files", sortByKind = true,
            kindFolders = mapOf("music" to (tree("Songs") to "Songs")),
            torrentUri = tree("Seeds"), torrentLabel = "Seeds",
        )
        assertEquals("Files", storage.folderName(s, "a.zip"))
        assertEquals("a picked folder comes before Movies/Dannex", "Files", storage.folderName(s, "film.mp4"))
        assertEquals("Songs", storage.folderName(s, "song.mp3"))
        assertEquals("Seeds", storage.folderName(s, "film.mp4", torrent = true))
        // The same as where it is saved.
        for (name in listOf("a.zip", "film.mp4", "song.mp3")) assertEquals(storage.folder(s, name).dir.name, storage.folderName(s, name))
    }

    @Test
    fun a_folder_that_is_gone() {
        val s = Settings(folderUri = "content://com.android.externalstorage.documents/tree/1234-5678%3AFilms", folderLabel = "Films")
        assertEquals("Download/Dannex", storage.folderName(s, "film.mp4"))
    }
}
